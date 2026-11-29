//! The Nether part of the planner's task graph (docs/SURVIVAL.md) and what to carry in.

use crate::survival::plan::{Action, Dimension, SurvivalPlan, TaskId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetherGather {
    pub task: TaskId,
    pub item: String,
    pub count: u32,
    pub blocks: Vec<String>,
    /// The tool to take, and whether the blocks drop nothing without it.
    pub tool: Option<(String, bool)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trip {
    /// In plan order, which respects the dependencies.
    pub gathers: Vec<NetherGather>,
    /// Tasks outside the Nether that must be finished before leaving.
    pub before: Vec<TaskId>,
}

/// Every Nether gathering task of the plan as one trip.
pub fn trip(plan: &SurvivalPlan) -> Trip {
    let mut out = Trip::default();
    for t in &plan.tasks {
        let Action::Gather { item, count, blocks, tool, dimension: Dimension::Nether, .. } = &t.action else { continue };
        let tool = tool.as_ref().map(|u| (u.item.clone(), u.required));
        out.gathers.push(NetherGather { task: t.id, item: item.clone(), count: *count, blocks: blocks.clone(), tool });
    }
    let inside: Vec<TaskId> = out.gathers.iter().map(|g| g.task).collect();
    let mut open: Vec<TaskId> = inside.clone();
    let mut seen = std::collections::BTreeSet::new();
    while let Some(id) = open.pop() {
        for &d in plan.tasks.get(id).map_or(&[][..], |t| &t.deps) {
            if seen.insert(d) {
                open.push(d);
            }
        }
    }
    out.before = seen.into_iter().filter(|d| !inside.contains(d)).collect();
    out
}

pub const MIN_FOOD: i32 = 16;
pub const MIN_BUILDING_BLOCKS: i32 = 64;
const GOLD_ARMOUR: [&str; 4] = ["golden_helmet", "golden_chestplate", "golden_leggings", "golden_boots"];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Readiness {
    /// Do not go in while any of these is open.
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
}

/// Check the pack before entering. `count` returns how many of an item are carried or worn;
/// `food` is the number of safe food items.
pub fn readiness(trip: &Trip, count: &dyn Fn(&str) -> i32, food: i32) -> Readiness {
    let mut r = Readiness::default();
    for g in &trip.gathers {
        if let Some((tool, true)) = &g.tool {
            if count(tool) < 1 {
                r.blockers.push(format!("{} needs {tool} (or a better one in hand)", g.item));
            }
        }
    }
    if count("flint_and_steel") < 1 {
        r.blockers.push("flint_and_steel to relight the way back".into());
    }
    if food < MIN_FOOD {
        r.blockers.push(format!("at least {MIN_FOOD} food"));
    }
    if count("cobblestone") < MIN_BUILDING_BLOCKS {
        r.blockers.push(format!("at least {MIN_BUILDING_BLOCKS} cobblestone (netherrack burns up to fireballs)"));
    }
    if GOLD_ARMOUR.iter().all(|a| count(a) < 1) {
        r.warnings.push("no gold armour: piglins will attack".into());
    }
    if count("obsidian") < 10 {
        r.warnings.push("no spare obsidian for a second portal".into());
    }
    r
}

/// Never used in the Nether: beds and charged anchors explode; water evaporates.
pub fn forbidden_in_nether(item: &str) -> bool {
    item.ends_with("_bed") || item == "water_bucket"
}
