//! The build loop. Every step is first applied to the simulator's world model, which says where
//! the bot must be afterwards; the real world is then made to agree or the run stops.

use super::excursion::safe_steps;
use super::needs::step_items;
use super::prepare::Ready;
use super::restock::Supply;
use super::state::{self, Saved};
use super::steps::{self, wrong_state};
use super::supply::{fetch_drops, go_to, Live};
use crate::exec_repair::Offset;
use crate::nav::Cell;
use crate::plan::{Plan, Step};
use crate::sim::{self, World};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::Hands;
use crate::world::BlockPos;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

/// How far dropped scaffold is fetched from.
const DROP_RADIUS: f64 = 8.0;

#[derive(Debug, Default)]
pub struct Report {
    pub steps_done: usize,
    pub placed: u32,
    pub scaffold_placed: u32,
    pub scaffold_broken: u32,
    pub chest_trips: u32,
    /// Why the run stopped early (it can be resumed).
    pub stopped: Option<String>,
    /// Blueprint blocks whose final state differs: (world position, wanted, difference).
    pub wrong: Vec<(BlockPos, String, String)>,
    /// Scaffold still standing at the end.
    pub leftover: Vec<BlockPos>,
}

pub struct Config {
    pub chests: Vec<BlockPos>,
    pub state_file: Option<PathBuf>,
    /// Break scaffold that no place with a way back shows by reach alone, instead of stopping.
    pub break_unseen: bool,
}

struct Builder<'a> {
    plan: &'a Plan,
    chests: &'a [BlockPos],
    break_unseen: bool,
    off: Offset,
    scaffold: String,
    world: World,
    supply: Supply<'a>,
    /// World cells scaffold was ever put into.
    scaffold_cells: HashSet<BlockPos>,
    /// Scaffold of this build standing now: the only blocks it may break.
    ours: HashSet<BlockPos>,
    report: Report,
}

impl Builder<'_> {
    /// Walk the collected level cells.
    fn flush(&mut self, h: &mut Hands, level: &mut Vec<Cell>) -> Result<()> {
        if !level.is_empty() {
            h.client.walk_level(&std::mem::take(level))?;
            h.apply();
            h.alive()?;
        }
        Ok(())
    }

    /// Never hover, and stand where the plan says (walking back over the ground if pushed away).
    fn on_plan(&mut self, h: &mut Hands) -> Result<()> {
        h.settle()?;
        let want = self.off.cell(self.world.feet);
        if h.cell() != want {
            h.idle(Duration::from_millis(300))?;
            go_to(h, want)?;
        }
        Ok(())
    }

    fn do_move(&mut self, h: &mut Hands, i: usize, from: Cell, to: Cell, level: &mut Vec<Cell>) -> Result<()> {
        let (a, b) = (self.off.cell(from), self.off.cell(to));
        if to.1 == from.1 {
            level.push(b);
            if matches!(self.plan.steps.get(i + 1), Some(Step::Move(n)) if n.1 == to.1) {
                return Ok(());
            }
            return self.flush(h, level);
        }
        self.flush(h, level)?;
        // a drop is only taken if the real world has the landing the plan expects
        if to.1 < from.1 && !h.is_solid(BlockPos::new(b.0, b.1 - 1, b.2)) {
            return fail(format!("nothing to land on at {b:?}: not dropping"));
        }
        h.client.walk_cells(&[a, b])?;
        h.apply();
        h.alive()
    }

    fn do_step(&mut self, h: &mut Hands, i: usize, before: Cell, level: &mut Vec<Cell>) -> Result<()> {
        let plan = self.plan;
        let off = self.off;
        let st = &plan.steps[i];
        if matches!(st, Step::Place { .. } | Step::Support { .. } | Step::Pillar(_)) {
            self.flush(h, level)?;
            self.supply.ensure(&mut Live { hands: h, chests: self.chests }, i)?;
        }
        match st {
            Step::Move(to) => return self.do_move(h, i, before, *to, level),
            Step::Pillar(c) => {
                let cell = off.cell(*c);
                steps::pillar(h, cell, &self.scaffold)?;
                self.scaffold_cells.insert(BlockPos::new(cell.0, cell.1, cell.2));
                self.ours.insert(BlockPos::new(cell.0, cell.1, cell.2));
                self.report.scaffold_placed += 1;
            }
            Step::Support { pos, clicks } => {
                let at = off.pos(*pos);
                steps::place(h, &self.scaffold, at, &self.scaffold, clicks, None, off)?;
                self.scaffold_cells.insert(at);
                self.ours.insert(at);
                self.report.scaffold_placed += 1;
            }
            Step::Place { pos, state, yaw, clicks } => {
                let Some((item, _)) = step_items(st).into_iter().next() else { return fail(format!("no item places {state}")) };
                let at = off.pos(*pos);
                if steps::place(h, &item, at, state, clicks, *yaw, off).is_err() {
                    // once more after a pause: a lagging server refuses clicks sent too early
                    h.idle(Duration::from_secs(1))?;
                    self.supply.ensure(&mut Live { hands: h, chests: self.chests }, i)?;
                    steps::place(h, &item, at, state, clicks, *yaw, off)?;
                }
                self.report.placed += 1;
            }
            Step::Break(p) => {
                self.flush(h, level)?;
                let at = off.pos(*p);
                let ours = self.ours.contains(&at);
                let how = steps::remove(h, at, ours, self.break_unseen)?;
                self.report.scaffold_broken += u32::from(how != steps::Removal::GoneAlready);
                self.ours.remove(&at);
                if !matches!(plan.steps.get(i + 1), Some(Step::Break(_))) {
                    self.on_plan(h)?;
                    let ids = [h.item_id(&self.scaffold)?];
                    fetch_drops(h, &ids, DROP_RADIUS)?;
                }
            }
            Step::Auto { .. } | Step::Checkpoint { .. } => self.flush(h, level)?,
        }
        Ok(())
    }

    /// Compare the whole blueprint and every scaffold cell with the server's blocks.
    fn audit(&mut self, h: &Hands) {
        for (c, state) in &self.world.blocks {
            if self.world.scaffold.contains(c) {
                continue;
            }
            let at = self.off.pos(BlockPos::new(c.0, c.1, c.2));
            if let Some(why) = wrong_state(h, at, state) {
                self.report.wrong.push((at, state.clone(), why));
            }
        }
        let part_of_build: HashSet<BlockPos> = self
            .world
            .blocks
            .keys()
            .filter(|c| !self.world.scaffold.contains(*c))
            .map(|c| self.off.pos(BlockPos::new(c.0, c.1, c.2)))
            .collect();
        self.report.leftover = self.scaffold_cells.iter().copied().filter(|p| !part_of_build.contains(p) && h.is_solid(*p)).collect();
        self.report.wrong.sort_by_key(|(p, ..)| (p.y, p.x, p.z));
        self.report.leftover.sort_by_key(|p| (p.y, p.x, p.z));
    }
}

pub fn run(h: &mut Hands, plan: &Plan, ready: &Ready, config: &Config, say: &mut dyn FnMut(&str)) -> Result<Report> {
    let (from, off) = (ready.from, ready.off);
    let safe = safe_steps(plan);
    let supply = Supply { plan, scaffold: &ready.scaffold, trips: 0, quiet_until: 0, safe };
    let world = World::new(plan.header.origin.1, plan.header.start);
    let mut b = Builder { plan, chests: &config.chests, break_unseen: config.break_unseen, off, scaffold: ready.scaffold.clone(), world, supply, scaffold_cells: HashSet::new(), ours: HashSet::new(), report: Report::default() };
    // replay what an earlier run did
    for (i, st) in plan.steps[..from].iter().enumerate() {
        sim::apply(&mut b.world, st).or_else(|m| fail(format!("step {}: {m}", i + 1)))?;
        if let Step::Support { pos, .. } = st {
            b.scaffold_cells.insert(off.pos(*pos));
        } else if let Step::Pillar((x, y, z)) = st {
            b.scaffold_cells.insert(off.pos(BlockPos::new(*x, *y, *z)));
        }
    }
    // what an earlier run of this very plan left standing is ours too
    b.ours = b.world.scaffold.iter().map(|c| off.pos(BlockPos::new(c.0, c.1, c.2))).collect();
    b.report.steps_done = from;
    if from > 0 {
        go_to(h, off.cell(b.world.feet))?;
    }
    // fill up before starting
    if !config.chests.is_empty() && from < plan.steps.len() {
        b.supply.trip(&mut Live { hands: h, chests: &config.chests }, from)?;
    }
    let plan_id = state::fingerprint(plan);
    let mut level = Vec::new();
    for (i, step) in plan.steps.iter().enumerate().skip(from) {
        let before = b.world.feet;
        let result = match sim::apply(&mut b.world, step) {
            Err(m) => fail(m),
            Ok(()) => b.do_step(h, i, before, &mut level),
        };
        // between walks the bot must be exactly where the model has it
        let result = result.and_then(|()| if level.is_empty() { b.on_plan(h) } else { Ok(()) });
        if let Err(e) = result {
            b.report.stopped = Some(format!("step {} ({step}): {e}", i + 1));
            break;
        }
        if level.is_empty() {
            b.report.steps_done = i + 1;
            if let Some(path) = &config.state_file {
                state::save(path, plan_id, Saved { steps_done: i + 1, off })?;
            }
        }
        if let Step::Checkpoint { n, count, .. } = step {
            say(&format!("checkpoint {n}: {count} blocks planned so far, {} placed this run", b.report.placed));
        }
    }
    h.settle()?;
    if b.report.stopped.is_none() {
        let ids = [h.item_id(&b.scaffold)?];
        fetch_drops(h, &ids, DROP_RADIUS)?;
    }
    h.idle(Duration::from_millis(800))?;
    b.audit(h);
    b.report.chest_trips = b.supply.trips;
    Ok(b.report)
}
