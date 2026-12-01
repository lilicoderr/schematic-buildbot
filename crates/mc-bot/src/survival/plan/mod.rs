//! The offline survival resource planner: from a material list and an inventory to an ordered
//! task graph (gather, craft, smelt, and what a person has to do). 1.21.1 data only.
//! See docs/SURVIVAL.md.

pub mod catalog;
pub mod early;
pub mod data;
pub mod fuel_trim;
pub mod gear;
pub mod graph;
pub mod hunt;
pub mod inventory;
pub mod manual;
pub mod merge;
pub mod natural;
#[cfg(test)]
mod replay;
pub mod report;
pub mod solve;
pub mod sources;
pub mod reserve;
pub mod time;
pub mod upgrade;
pub mod stations;
pub mod tools;
pub mod wanted;

pub use graph::{Action, Blocked, Dimension, ManualReason, SurvivalPlan, Task, TaskId, ToolUse};
pub use inventory::Inventory;
pub use wanted::wanted_for;

use catalog::Catalog;
use solve::{Deps, OwnedTool, Solver};
use std::collections::BTreeMap;

/// Plans how to end up holding `wanted` (item → count), starting from `have`. Deterministic.
pub fn plan(wanted: &BTreeMap<String, u32>, have: &Inventory) -> SurvivalPlan {
    plan_with(wanted, have, Options::default())
}

/// What the planner may assume about the world.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Hold food, blocks, torches and arrows at the end too.
    pub reserve: Option<reserve::Reserve>,
    /// No coal ore is known nearby: furnaces burn logs and torches use charcoal.
    pub no_coal: bool,
}

pub fn plan_with(wanted: &BTreeMap<String, u32>, have: &Inventory, options: Options) -> SurvivalPlan {
    let with_reserve = options.reserve.map(|r| reserve::with_reserve(wanted, have, r));
    let wanted = with_reserve.as_ref().unwrap_or(wanted);
    let mut solver = Solver { no_coal: options.no_coal, ..Solver::default() };
    for (item, &count) in &have.items {
        solver.add_lot(item, count, None);
    }
    for (item, uses) in &have.tools {
        solver.tools.push(OwnedTool { item: item.clone(), uses: *uses, made_by: Deps::new() });
    }
    let mut out = SurvivalPlan::default();
    // Materials already carried are set aside first, so making other things cannot use them up.
    let mut missing: Vec<(&str, u32)> = Vec::new();
    // Held tools that satisfy a wanted item stay usable for making the rest (a wanted diamond
    // pickaxe also mines the wanted obsidian).
    let mut kept: Vec<OwnedTool> = Vec::new();
    // the pooled meat want is met after the rest (see `Solver::acquire_meat`)
    let mut meat = 0;
    for (item, &count) in wanted {
        if item == hunt::MEAT {
            meat += count;
            continue;
        }
        let mut left = solver.take(item, count, &mut Deps::new());
        while left > 0 {
            let Some(at) = solver.tools.iter().position(|t| &t.item == item && t.made_by.is_empty()) else { break };
            kept.push(solver.tools.remove(at));
            *solver.from_inventory.entry(item.clone()).or_default() += 1;
            left -= 1;
        }
        if left == 0 {
            continue;
        }
        if Catalog::get().method(item).is_none() {
            out.unobtainable.push(Blocked { item: item.clone(), count: left, chain: catalog::blocked_chain(item) });
        } else {
            missing.push((item, left));
        }
    }
    solver.tools.extend(kept);
    for (item, count) in missing {
        solver.acquire(item, count, &mut Deps::new());
    }
    if meat > 0 {
        solver.acquire_meat(meat);
    }
    for (item, lots) in &solver.lots {
        let surplus: u32 = lots.iter().filter(|l| l.source.is_some()).map(|l| l.count).sum();
        if surplus > 0 {
            out.leftovers.insert(item.clone(), surplus);
        }
    }
    out.from_inventory = solver.from_inventory;
    out.tasks = merge::merge(solver.tasks);
    for (item, n) in fuel_trim::trim(&mut out.tasks, &out.from_inventory, wanted) {
        if let Some(left) = out.leftovers.get_mut(&item) {
            *left = left.saturating_sub(n);
        }
    }
    out.leftovers.retain(|_, n| *n > 0);
    out
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod hunt_tests;
#[cfg(test)]
mod progression_tests;
