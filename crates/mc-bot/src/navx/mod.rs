//! Cost-based navigation core (ideas from public bot pathfinders; own code, see docs/RESEARCH.md).
//!
//! Pure functions over a [`Grid`]: per-move costs (walk, diagonal, ascend, fall with damage,
//! ladder, swim, tunnel, bridge, pillar, dig down), goal types, a node budget with partial-path
//! fallback and an incremental [`Navigator`] that replans when blocks change. The bot never flies.

pub mod goal;
pub mod moves;
pub mod search;
pub mod walk;

pub use goal::Goal;
pub use moves::{moves_from, Move, MoveKind};
pub use search::{plan, plan_with, Navigator, Plan};
pub use walk::{flag_from, ground_prefix, sprint_chunks, sprint_flags, swim_prefix};

pub type Cell = (i32, i32, i32);

/// What a cell holds, as far as movement cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blk {
    Air,
    /// Full block that can be broken.
    Solid,
    /// Full block that cannot be broken (bedrock, obsidian without a tool).
    Hard,
    Water,
    Lava,
    /// Cactus, fire, magma, sweet berries: never entered, neighbours cost extra.
    Hazard,
    /// Ladder or vine.
    Climb,
}

impl Blk {
    /// The body can occupy the cell.
    pub fn passable(self) -> bool {
        matches!(self, Blk::Air | Blk::Water | Blk::Climb)
    }
    pub fn full(self) -> bool {
        matches!(self, Blk::Solid | Blk::Hard)
    }
}

pub trait Grid {
    fn at(&self, c: Cell) -> Blk;
}

/// Tunable costs and permissions. Costs are roughly game ticks.
#[derive(Debug, Clone)]
pub struct Cfg {
    pub max_nodes: usize,
    pub can_break: bool,
    pub can_place: bool,
    /// Longest fall considered at all.
    pub max_fall: i32,
    /// Extra cost per block fallen beyond 3 (a heart of damage each).
    pub fall_damage_cost: u32,
    pub break_cost: u32,
    pub place_cost: u32,
    pub lava_near_cost: u32,
    pub hazard_near_cost: u32,
}

impl Default for Cfg {
    fn default() -> Self {
        Cfg {
            max_nodes: 20_000,
            can_break: false,
            can_place: false,
            max_fall: 3,
            fall_damage_cost: 60,
            break_cost: 20,
            place_cost: 12,
            lava_near_cost: 40,
            hazard_near_cost: 20,
        }
    }
}

#[cfg(test)]
mod tests;
