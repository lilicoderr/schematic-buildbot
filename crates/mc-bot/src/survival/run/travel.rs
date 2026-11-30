//! Following a way move by move, re-planning when the world disagrees.

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::ground::passable;
use super::moves::{Kind, Move};
use super::path::{find, Limits, NEAR};
use super::safety::{at, safe_to_dig, View};
use crate::nav::Cell;
use std::collections::{HashMap, HashSet};

const REPLANS: usize = 12;

impl<B: Body> Run<B> {
    /// [`Self::plan_way`] with a given gear, whose dig-rule answers may already be cached.
    pub fn plan_way_with(
        &self,
        gear: &super::moves::Gear,
        goal: &dyn Fn(Cell) -> bool,
        estimate: &dyn Fn(Cell) -> u32,
        limits: Limits,
    ) -> Option<Vec<Move>> {
        // the world does not change during a search: every block is asked for once
        let seen: std::cell::RefCell<HashMap<crate::world::BlockPos, Option<&'static str>>> = Default::default();
        let view = |p| *seen.borrow_mut().entry(p).or_insert_with(|| self.body.block(p));
        find(&view, gear, self.body.feet(), goal, estimate, &HashSet::new(), limits)
    }

    pub fn plan_way(
        &self,
        goal: &dyn Fn(Cell) -> bool,
        estimate: &dyn Fn(Cell) -> u32,
        banned: &HashSet<Cell>,
        limits: Limits,
    ) -> Option<Vec<Move>> {
        let view = |p| self.body.block(p);
        find(&view, &self.gear(), self.body.feet(), goal, estimate, banned, limits)
    }

    pub fn do_move(&mut self, step: &Move) -> Res<()> {
        let rules = self.rules();
        for &p in &step.digs {
            let body = &self.body;
            let view: &View = &|q| body.block(q);
            match view(p) {
                Some(n) if passable(n) => continue,
                _ if !safe_to_dig(view, &rules, p) => return soft(format!("digging {p:?} is no longer safe")),
                _ => self.body.dig(p)?,
            }
            self.forget_placed(p);
        }
        match step.kind {
            Kind::Walk | Kind::Up | Kind::Down => self.body.step(step.to)?,
            Kind::Swim => self.body.swim_up()?,
            Kind::Bridge => {
                let Some(item) = self.scaffold_item() else { return soft("out of blocks to bridge with") };
                let floor = (step.to.0, step.to.1 - 1, step.to.2);
                self.body.bridge(item, at(floor))?;
                self.state.placed.insert(floor);
                self.body.step(step.to)?;
            }
            Kind::Pillar => {
                let Some(item) = self.scaffold_item() else { return soft("out of blocks to pillar with") };
                let under = self.body.feet();
                self.body.pillar(item)?;
                self.state.placed.insert(under);
            }
        }
        self.count_breath(if step.kind == Kind::Swim { 8 } else { 10 });
        if self.body.feet() != step.to {
            return soft(format!("ended at {:?} instead of {:?}", self.body.feet(), step.to));
        }
        Ok(())
    }

    pub(super) fn surroundings(&self) -> String {
        let (x, y, z) = self.body.feet();
        let view = |p| self.body.block(p);
        let found = super::moves::moves(&view, &self.gear(), (x, y, z));
        let mut out = format!("DIAG feet {x} {y} {z}: {} moves {:?}", found.len(), found.iter().map(|m| (m.to, m.kind)).collect::<Vec<_>>());
        for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            let column: Vec<_> = (-2..=2).map(|dy| self.body.block(at((x + dx, y + dy, z + dz)))).map(|n| n.unwrap_or("?")).collect();
            out.push_str(&format!("
  {dx},{dz}: {column:?}"));
        }
        out
    }

    /// Go to a cell satisfying `goal`.
    pub fn go(&mut self, goal: &dyn Fn(&B, Cell) -> bool, estimate: &dyn Fn(Cell) -> u32) -> Res<()> {
        let mut banned = HashSet::new();
        let mut failures: HashMap<Cell, u32> = HashMap::new();
        let mut last = String::from("no safe way found");
        for _ in 0..REPLANS {
            if goal(&self.body, self.body.feet()) {
                return Ok(());
            }
            let body = &self.body;
            let Some(way) = self.plan_way(&|c| goal(body, c), estimate, &banned, NEAR) else {
                if std::env::var_os("SURVIVAL_DIAG").is_some() {
                    let diag = self.surroundings();
                    self.say(diag);
                }
                if last == "no safe way found" {
                    last = self.why_no_way();
                }
                return soft(last);
            };
            for step in &way {
                if self.upkeep()? {
                    break;
                }
                self.breathe_in_time()?;
                match self.do_move(step) {
                    Ok(()) => {}
                    Err(Fail::Soft(why)) => {
                        last = why;
                        let n = failures.entry(step.to).or_default();
                        *n += 1;
                        if *n >= 2 {
                            banned.insert(step.to);
                        }
                        self.body.rest(300)?;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        if goal(&self.body, self.body.feet()) {
            return Ok(());
        }
        soft(format!("gave up walking: {last}"))
    }

    /// Get within `near` blocks (horizontally) of (x, z), in legs of the loaded area.
    pub fn travel_to(&mut self, x: i32, z: i32, near: i32) -> Res<()> {
        let dist = move |c: Cell| (c.0 - x).abs() + (c.2 - z).abs();
        self.toward = Some((x, z));
        let out = self.travel_legs(x, z, near, &dist);
        self.toward = None;
        self.water = Default::default();
        out
    }

    fn travel_legs(&mut self, x: i32, z: i32, near: i32, dist: &dyn Fn(Cell) -> i32) -> Res<()> {
        for _ in 0..400 {
            let now = dist(self.body.feet());
            if now <= near {
                return Ok(());
            }
            self.cross_water(x, z, near)?;
            let leg = (now - 24).max(near);
            // bridging costs 70 a block: a guess of 10 would make the search fan out over the sea
            let per = if self.water == super::moves::WaterMode::Bridge {
                60
            } else {
                10
            };
            self.go(&|_, c| dist(c) <= leg, &|c| dist(c) as u32 * per)?;
        }
        soft("the destination stays out of reach")
    }
}
