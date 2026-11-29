//! What the decision sees, and what it can answer.

use super::grid::Grid;
use super::mobs::Hostile;
use super::threat::Strength;
use crate::nav::Cell;
use crate::world::{BlockPos, Vec3};

pub struct View<'a> {
    pub grid: &'a dyn Grid,
    pub feet: Vec3,
    pub mobs: &'a [Hostile],
    /// Every living entity that is not one of the four mobs: never harmed.
    pub bystanders: &'a [Vec3],
    /// Arrows and other projectiles in flight (velocity per tick).
    pub projectiles: &'a [super::projectile::Projectile],
    pub me: Strength,
    /// Ticks since the last swing or weapon change, and ticks a full charge needs.
    pub since_swing: i32,
    pub charge: i32,
    /// The held weapon sweeps (a sword).
    pub sweeping: bool,
    pub has_food: bool,
    /// Blocks in the inventory that can be placed.
    pub blocks: i32,
    pub bow: Bow,
    /// Ticks since the meal in progress began (0: not eating).
    pub eating: i32,
    /// Gear wear and carried food (supply.rs).
    pub wear: super::supply::Wear,
}

/// The bow side of the inventory and the draw in progress.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bow {
    pub have: bool,
    pub arrows: i32,
    /// Ticks the bow has been drawn (0: not drawing).
    pub drawn: i32,
    /// The bow is the item in hand.
    pub in_hand: bool,
}

impl View<'_> {
    pub fn charged(&self) -> bool {
        self.since_swing >= self.charge
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// Turn to `aim` and attack mob `id` (reach and sight already checked); a non-empty `path` is
    /// walked in the same tick, after the swing (hit and step back).
    Strike { id: i32, aim: Vec3, sprint: bool, path: Vec<Cell> },
    /// Raise the shield toward `face`; walk `path` slowly meanwhile.
    Block { face: Vec3, path: Vec<Cell> },
    /// Walk along `path`, looking at `face` if given.
    Move { path: Vec<Cell>, face: Option<Vec3>, sprint: bool, why: Why },
    /// Out of an arrow's line: step `walk` (blocks, at most a sprint step) at once, jumping if
    /// asked, looking at `face` (dodge_move.rs).
    Dodge { walk: (f64, f64), jump: bool, face: Option<Vec3> },
    /// Aim `yaw`/`pitch` (degrees) with the bow; keep drawing, or let go when `release`.
    Shoot { yaw: f32, pitch: f32, release: bool },
    /// Stand and watch `face`.
    Hold { face: Vec3 },
    /// Start eating, or go on with the meal.
    Eat,
    /// Let go of the food: nothing is consumed before the meal is finished.
    StopEat,
    /// Put one block of the hotbar into the free cell `at` (block_tactics.rs).
    Place { at: BlockPos },
    /// Break one of the bot's own blocks (the door of its shelter, shelter.rs).
    Open { at: BlockPos },
    /// Jump now; with `place`, also put a block there (under the feet, once they are above its top).
    Rise { place: Option<BlockPos> },
    /// Empty the lava bucket into the free cell `at` (bucket.rs).
    Pour { at: BlockPos },
    /// No way out: close the cell with blocks.
    WallIn,
    /// No mob left nearby.
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Get out of a swelling creeper's reach.
    Blast,
    Flee,
    /// Step back until the weapon is charged.
    Kite,
    TakeSpot,
    Cover,
    Approach,
}

/// What persists between decisions, to stop dithering.
#[derive(Debug, Default)]
pub struct Memory {
    /// The chosen fighting position.
    pub spot: Option<Cell>,
    /// Decisions since the spot was last chosen.
    pub spot_age: u32,
    pub fleeing: bool,
    /// Progress watch of the retreat (breakout.rs): no progress means fighting.
    pub flee_stall: super::breakout::Stall,
    /// Decisions spent breaking archers' sight since the last swing.
    pub cover_ticks: u32,
    /// Decisions spent getting out of a ring since the last swing.
    pub ring_ticks: u32,
    /// Blocks placed against archers in this fight.
    pub placed_count: u32,
    /// The cell in which the funnel (lane blocks) was started.
    pub funnel: Option<crate::nav::Cell>,
    /// The cells of the shelter door while it is open or being opened (foot, head).
    pub gap: Vec<BlockPos>,
    /// Shelter bookkeeping: ticks waited, the fewest threats seen, the shooting window, an escape
    /// under way, the cell of the shelter and the phase name for logs.
    pub shelter_ticks: u32,
    pub shelter_threats: usize,
    pub window: Option<BlockPos>,
    pub escaping: bool,
    pub shelter_cell: Option<Cell>,
    pub phase: &'static str,
    /// Ticks the shield stays up for an arrow that was loosed but has not landed yet.
    pub arrow_hold: u32,
    /// An arrow assumed to be flying: ticks until it lands, and where it was loosed from.
    pub arrow: Option<(i32, Vec3)>,
    /// The archer the shield last faced, kept so that the facing does not flip between two.
    pub focus: Option<Vec3>,
    /// The dodge in progress, and whether a dodge is preferred to the shield (dodge_move.rs).
    pub dodge: Option<super::dodge_move::Move>,
    pub dodge_first: super::dodge_move::DodgeFirst,
    /// Plan B state (planb.rs).
    pub planb: super::planb::PlanMem,
}
