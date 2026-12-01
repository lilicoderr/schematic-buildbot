//! The task graph: the interface between the planner and the executor (docs/SURVIVAL.md).

use std::collections::BTreeMap;

/// Index of a task in [`SurvivalPlan::tasks`]. Dependencies always have smaller ids.
pub type TaskId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dimension {
    Overworld,
    Nether,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ManualReason {
    MobDrop,
    Loot,
    SilkTouch,
    /// Something done to a block in the world (strip, harden, shear, wait).
    WorldAction,
    FillBucket,
    /// No automated source is known (trading, fishing, structures, ...).
    NoSource,
}

/// The tool to hold while gathering.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ToolUse {
    /// The tool item the plan counted durability on; an equal or better one also works.
    pub item: String,
    /// True when the blocks drop nothing without a tool of this kind and tier.
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Mine any of `blocks` until `count` more `item` are in the inventory.
    Gather {
        item: String,
        count: u32,
        blocks: Vec<String>,
        /// Estimated blocks to break (more than `count` when drops are random).
        breaks: u32,
        random_drop: bool,
        tool: Option<ToolUse>,
        dimension: Dimension,
        /// Estimated digging time alone (no walking or searching).
        dig_ticks: u64,
    },
    /// Craft `item` `times` times; each time uses `inputs` and yields `per_craft`.
    Craft {
        item: String,
        per_craft: u32,
        times: u32,
        /// True: 3x3 grid, a placed crafting table is needed.
        table: bool,
        inputs: Vec<(String, u32)>,
        /// Shaped recipes: rows split by `/`; a digit indexes `inputs`, `.` is empty.
        pattern: Option<String>,
    },
    /// Smelt `count` x `input` into `item` in a furnace, burning `fuel_count` x `fuel`.
    Smelt { item: String, count: u32, input: String, fuel: String, fuel_count: u32 },
    /// Kill `mobs` until `count` more `item` are in the inventory (about `kills` kills).
    Hunt {
        item: String,
        count: u32,
        mobs: Vec<String>,
        kills: u32,
        /// Monsters: only when the run may go after them, and at night or in the dark.
        hostile: bool,
        /// Estimated time of the kills alone.
        seconds: u32,
        /// Raw meat for a pooled meat want: any of `mobs` counts, and the meat is cooked after.
        pooled: bool,
    },
    /// Upgrade at a smithing table (`inputs` = template, base, addition per result).
    Smith { item: String, count: u32, inputs: Vec<(String, u32)> },
    /// The bot cannot do this: a person has to provide `count` x `item`. `inputs` get used up.
    Manual { item: String, count: u32, reason: ManualReason, hint: String, inputs: Vec<(String, u32)> },
}

impl Action {
    /// The item the task adds to the inventory, and how many.
    pub fn output(&self) -> (&str, u32) {
        match self {
            Action::Gather { item, count, .. } | Action::Smelt { item, count, .. } | Action::Hunt { item, count, .. } => (item, *count),
            Action::Smith { item, count, .. } | Action::Manual { item, count, .. } => (item, *count),
            Action::Craft { item, per_craft, times, .. } => (item, per_craft * times),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub id: TaskId,
    pub action: Action,
    /// Tasks that must be finished first.
    pub deps: Vec<TaskId>,
}

/// A material that cannot be had in survival at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked {
    pub item: String,
    pub count: u32,
    /// From the wanted material down to the item that does not exist in survival.
    pub chain: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurvivalPlan {
    /// In a valid execution order: `tasks[i].id == i`.
    pub tasks: Vec<Task>,
    pub unobtainable: Vec<Blocked>,
    /// Taken from the starting inventory.
    pub from_inventory: BTreeMap<String, u32>,
    /// Surplus the plan makes but does not use.
    pub leftovers: BTreeMap<String, u32>,
}
