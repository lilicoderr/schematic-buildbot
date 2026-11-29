//! What the decision sees, and what it can answer.

use super::grid::Grid;
use super::mobs::Hostile;
use super::threat::Strength;
use crate::nav::Cell;
use crate::world::Vec3;

#[derive(Clone, Copy)]
pub struct View<'a> {
    pub grid: &'a dyn Grid,
    pub feet: Vec3,
    pub mobs: &'a [Hostile],
    /// Every living entity that is not one of the four mobs: never harmed.
    pub bystanders: &'a [Vec3],
    /// The players among them: no fight is ever carried toward one.
    pub players: &'a [Vec3],
    pub me: Strength,
    /// Ticks since the last swing or weapon change, and ticks a full charge needs.
    pub since_swing: i32,
    pub charge: i32,
    /// The held weapon sweeps (a sword).
    pub sweeping: bool,
    /// A weapon that does not sweep is carried too.
    pub spare: bool,
    pub has_food: bool,
    /// Blocks in the inventory that can be placed.
    pub blocks: i32,
}

impl View<'_> {
    pub fn charged(&self) -> bool {
        self.since_swing >= self.charge
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// Turn to `aim` and attack mob `id` (reach and sight already checked).
    Strike { id: i32, aim: Vec3, sprint: bool },
    /// Raise the shield toward `face`; walk `path` slowly meanwhile.
    Block { face: Vec3, path: Vec<Cell> },
    /// Walk along `path`, looking at `face` if given.
    Move { path: Vec<Cell>, face: Option<Vec3>, sprint: bool, why: Why },
    /// Stand and watch `face`.
    Hold { face: Vec3 },
    Eat,
    /// No way out: close the cell with blocks.
    WallIn,
    /// No mob left nearby.
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Get out of a swelling creeper's reach.
    Blast,
    /// Climb out of lava, fire or water.
    GetOut,
    Flee,
    /// Step back until the weapon is charged.
    Kite,
    TakeSpot,
    Cover,
    Approach,
    /// Away from a cliff or lava.
    Edge,
}

/// What persists between decisions, to stop dithering.
#[derive(Debug, Default)]
pub struct Memory {
    /// The chosen fighting position.
    pub spot: Option<Cell>,
    /// Decisions since the spot was last chosen.
    pub spot_age: u32,
    pub fleeing: bool,
    /// Decisions spent breaking archers' sight since the last swing.
    pub cover_ticks: u32,
    /// Decisions spent getting out of a ring since the last swing.
    pub ring_ticks: u32,
    /// Decisions spent waiting for mobs that do not come.
    pub idle_ticks: u32,
}
