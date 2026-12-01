//! Following a way move by move, re-planning when the world disagrees.

use super::arbiter::{drifted, in_zone, keep_away, set_no_detour, WalkScope, AVOID_REPLANS, ZONE_STEP};
use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::ground::passable;
use super::moves::{Kind, Move};
use super::path::{find, Costs, Limits, NEAR};
use super::safety::{at, safe_to_dig, View};
use crate::nav::Cell;
use std::collections::{HashMap, HashSet};

const REPLANS: usize = 12;

impl<B: Body> Run<B> {
    /// Extra step cost of the keep-away zones round the mobs now (see `arbiter::keep_away`).
    fn zone_cost(&self) -> impl Fn(Cell) -> u32 {
        let centers = keep_away(&self.body);
        move |c| if in_zone(&centers, c) { ZONE_STEP } else { 0 }
    }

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
        let zone = self.zone_cost();
        let way = find(&view, gear, self.body.feet(), goal, estimate, &Costs { banned: &HashSet::new(), extra: &zone }, limits);
        self.remember_shore(gear);
        way
    }

    pub fn plan_way(
        &self,
        goal: &dyn Fn(Cell) -> bool,
        estimate: &dyn Fn(Cell) -> u32,
        banned: &HashSet<Cell>,
        limits: Limits,
    ) -> Option<Vec<Move>> {
        let view = |p| self.body.block(p);
        let zone = self.zone_cost();
        let gear = self.gear();
        let way = find(&view, &gear, self.body.feet(), goal, estimate, &Costs { banned, extra: &zone }, limits);
        self.remember_shore(&gear);
        way
    }

    /// Keep the dry ground a search found while in water, for the next search in that water.
    fn remember_shore(&self, gear: &super::moves::Gear) {
        if let Some(shore) = gear.found.take() {
            *self.shore.borrow_mut() = Some(shore);
        }
    }

    /// The way [`Self::plan_way`] would take with no keep-away zones (for comparing the two).
    fn plan_way_unzoned(&self, goal: &dyn Fn(Cell) -> bool, estimate: &dyn Fn(Cell) -> u32, banned: &HashSet<Cell>) -> Option<Vec<Move>> {
        let view = |p| self.body.block(p);
        let none = |_: Cell| 0u32;
        find(&view, &self.gear(), self.body.feet(), goal, estimate, &Costs { banned, extra: &none }, NEAR)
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
        // the swim budget carries over replans: only dry ground starts a new one
        let wet = self.body.block(at(step.to)) == Some("water");
        self.swim_run = if wet { self.swim_run + 1 } else { 0 };
        if !wet {
            *self.shore.borrow_mut() = None;
        }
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

    /// Go to a cell satisfying `goal`. The water budget is settled on every exit (see `settle_water`).
    pub fn go(&mut self, goal: &dyn Fn(&B, Cell) -> bool, estimate: &dyn Fn(Cell) -> u32) -> Res<()> {
        let out = self.go_walk(goal, estimate);
        self.settle_water(&out);
        out
    }

    /// Forget the swim count and the shore found when the walk ends on dry ground or dead; a walk
    /// that ends still in water keeps them, so the cap is not reset by stopping in the water.
    pub(super) fn settle_water<T>(&mut self, out: &Res<T>) {
        let dead = matches!(out, Err(Fail::Died));
        if dead || self.body.block(at(self.body.feet())) != Some("water") {
            self.swim_run = 0;
            *self.shore.borrow_mut() = None;
        }
    }

    fn go_walk(&mut self, goal: &dyn Fn(&B, Cell) -> bool, estimate: &dyn Fn(Cell) -> u32) -> Res<()> {
        // keep-away applies while this walk runs; the no-detour flag is cleared on every exit
        let _walk = WalkScope::begin();
        let mut banned = HashSet::new();
        let mut failures: HashMap<Cell, u32> = HashMap::new();
        let mut last = String::from("no safe way found");
        let mut drifts = 0;
        for _ in 0..REPLANS {
            if goal(&self.body, self.body.feet()) {
                return Ok(());
            }
            let body = &self.body;
            let planned = keep_away(body);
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
            // no detour: the zoned way leaves the bot in its zones no less than the plain way does
            // (a corridor past the mobs); then the fight code keeps the body
            let blocked = !planned.is_empty() && {
                let exposed = |w: &[Move]| w.iter().filter(|m| in_zone(&planned, m.to)).count();
                let plain = self.plan_way_unzoned(&|c| goal(body, c), estimate, &banned);
                plain.is_some_and(|p| exposed(&way) > 0 && exposed(&way) >= exposed(&p))
            };
            set_no_detour(blocked);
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
                // the mobs moved: plan the way round them again (a few times per walk at most)
                if drifts < AVOID_REPLANS && drifted(&planned, &keep_away(&self.body)) {
                    drifts += 1;
                    break;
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
        self.settle_water(&out);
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
