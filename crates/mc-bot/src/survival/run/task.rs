//! Executing one planned task, and choosing which one is next.

use super::body::{soft, Body, Res};
use super::ctx::Run;
use super::explore::Explorer;
use super::gather::Quarry;
use super::wood::SPECIES;
use crate::survival::nether::dimension::Dim;
use crate::survival::plan::{Action, Dimension, SurvivalPlan, Task};
use std::collections::BTreeSet;

/// Whether the bot cannot do this: it is for a person or in another dimension.
fn beyond(action: &Action, monsters: bool) -> bool {
    match action {
        Action::Manual { .. } | Action::Smith { .. } => true,
        Action::Hunt { hostile, .. } => *hostile && !monsters,
        Action::Gather { dimension, .. } => *dimension != Dimension::Overworld,
        _ => false,
    }
}

/// What stands between the bot and the whole plan, as "count x item" lines. Empty: the bot can
/// do all of it.
pub fn out_of_reach(plan: &SurvivalPlan) -> Vec<String> {
    let tasks = plan.tasks.iter().filter(|t| beyond(&t.action, false)).map(|t| {
        let (item, n) = t.action.output();
        format!("{n} x {item}")
    });
    let never = plan.unobtainable.iter().map(|b| format!("{} x {} (unobtainable)", b.count, b.item));
    tasks.chain(never).collect()
}

/// The first task the bot can do: not for a person, in the overworld, and not waiting for one.
pub fn next_task(plan: &SurvivalPlan) -> Option<&Task> {
    next_task_with(plan, false)
}

/// [`next_task`]; `monsters`: hunting them is allowed right now.
pub fn next_task_with(plan: &SurvivalPlan, monsters: bool) -> Option<&Task> {
    let mut blocked = BTreeSet::new();
    for task in &plan.tasks {
        if beyond(&task.action, monsters) || task.deps.iter().any(|d| blocked.contains(d)) {
            blocked.insert(task.id);
        } else {
            return Some(task);
        }
    }
    None
}

/// The stations the plan still works at: a table for crafts that need one, a furnace for smelting.
pub fn stations_wanted(plan: &SurvivalPlan) -> Vec<String> {
    let mut out = Vec::new();
    for task in &plan.tasks {
        let name = match &task.action {
            Action::Craft { table: true, .. } => "crafting_table",
            Action::Smelt { .. } => "furnace",
            _ => continue,
        };
        if !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// What the plan still wants to consume (not to be put away).
pub fn needed(plan: &SurvivalPlan) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for task in &plan.tasks {
        match &task.action {
            Action::Craft { inputs, .. } => out.extend(inputs.iter().map(|i| i.0.clone())),
            Action::Smelt { input, fuel, .. } => out.extend([input.clone(), fuel.clone()]),
            _ => {}
        }
    }
    for s in SPECIES {
        if out.contains("oak_log") || out.contains("oak_planks") {
            out.extend([format!("{s}_log"), format!("{s}_planks")]);
        }
    }
    out
}

impl<B: Body> Run<B> {
    /// An Overworld gather never digs in the Nether or the End: the portal hook walks back first,
    /// and when that is not possible the task waits (a logged soft failure, the plan goes on).
    fn overworld_first(&mut self) -> Res<()> {
        let Some(now) = self.body.dimension() else { return Ok(()) };
        if now == Dim::Overworld {
            return Ok(());
        }
        match crate::survival::dragon::ensure_dimension(self, Dim::Overworld) {
            Ok(()) => Ok(()),
            Err(out) => soft(format!("in the {}, an overworld gather waits ({out:?})", now.name())),
        }
    }

    pub fn execute(&mut self, task: &Task, explorer: &mut Explorer) -> Res<()> {
        if matches!(task.action, Action::Gather { dimension: Dimension::Overworld, .. }) {
            self.overworld_first()?;
        }
        let woods = self.woods.clone();
        match &task.action {
            Action::Gather { item, count, blocks, tool, .. } => {
                self.reclaim_stations()?;
                let names = woods.names(item);
                let mut kinds: Vec<String> = blocks.clone();
                kinds.extend(blocks.iter().flat_map(|b| woods.names(b)));
                kinds.sort();
                kinds.dedup();
                let have: u32 = names.iter().map(|n| self.body.count(n)).sum();
                self.gather(
                    &Quarry {
                        items: names.iter().map(String::as_str).collect(),
                        blocks: kinds.iter().map(String::as_str).collect(),
                        total: have + count,
                        needs_tool: tool.as_ref().is_some_and(|t| t.required),
                    },
                    explorer,
                )
            }
            Action::Hunt { item, count, mobs, hostile, .. } => {
                self.reclaim_stations()?;
                self.hunt_task(item, *count, mobs, *hostile, explorer)
            }
            Action::Craft { item, times, table, inputs, pattern, .. } => {
                self.craft_task(&woods, item, *times, *table, inputs, pattern.as_deref())
            }
            Action::Smelt { item, count, input, fuel, fuel_count } => {
                self.smelt_task(&woods, item, *count, input, fuel, *fuel_count)
            }
            Action::Smith { .. } | Action::Manual { .. } => soft("a person has to do this"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::plan::{plan, Inventory};
    use crate::survival::run::mock::Mock;
    use crate::survival::run::{Fail, State};
    use crate::world::BlockPos;
    use std::collections::BTreeMap;

    fn stone(p: BlockPos) -> &'static str {
        if p.y <= 63 { "stone" } else { "air" }
    }

    /// The Overworld gather of `item` the planner makes from `have`.
    fn overworld_gather(item: &str, have: &Inventory) -> Task {
        let p = plan(&BTreeMap::from([(item.to_string(), 1)]), have);
        p.tasks
            .into_iter()
            .find(|t| matches!(&t.action, Action::Gather { item: i, dimension: Dimension::Overworld, .. } if i == item))
            .expect("an overworld gather")
    }

    #[test]
    fn an_overworld_gather_never_digs_in_the_nether() {
        let have = Inventory::parse("stone_pickaxe 1").unwrap();
        let task = overworld_gather("cobblestone", &have);
        let mut body = Mock::new(stone);
        body.inv = have.clone();
        body.dim = Some(Dim::Nether);
        let mut run = Run::new(body, State::default());
        match run.execute(&task, &mut Explorer::default()) {
            Err(Fail::Soft(why)) => assert!(why.contains("overworld gather waits"), "{why}"),
            other => panic!("the overworld gather ran in the Nether: {other:?}"),
        }
        assert_eq!(run.body.dug, 0, "nothing was dug in the Nether");
    }

    #[test]
    fn an_overworld_gather_runs_in_the_overworld() {
        let have = Inventory::parse("stone_pickaxe 1").unwrap();
        let task = overworld_gather("cobblestone", &have);
        let mut body = Mock::new(stone);
        body.inv = have.clone();
        body.dim = Some(Dim::Overworld);
        let mut run = Run::new(body, State::default());
        let res = run.execute(&task, &mut Explorer::default());
        assert!(!matches!(&res, Err(Fail::Soft(w)) if w.contains("overworld gather waits")), "{res:?}");
        assert!(run.body.dug > 0, "the gather dug in the Overworld");
    }
}
