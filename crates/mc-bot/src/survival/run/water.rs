//! Crossing water: what to do about a lake or an ocean between the bot and where it goes,
//! chosen by a time estimate, and what to say when there is no way across.

use super::safety::{at, View};
use crate::nav::Cell;
use crate::swim::ticks_to_swim;

/// Walking pace in ticks per block (4.3 blocks/s).
const WALK: f64 = 4.65;
/// Placing a bridge block and stepping onto it, per block.
const BRIDGE: f64 = 16.0;
/// Rowing a boat, per block (about 8 blocks/s).
const BOAT: f64 = 2.5;
/// Planks to craft a boat, and ticks to craft, place and board it.
pub const BOAT_PLANKS: u32 = 5;
const BOAT_SETUP: f64 = 250.0;
/// A swim this wide is slow and open to drowned and hunger: it counts double beyond it.
const LONG_SWIM: f64 = 60.0;
/// The widest water the bot swims at all (blocks). Wider water is bridged, rowed or walked round.
pub const MAX_SWIM: u32 = 32;
/// Blocks kept in the inventory after a bridge.
const BRIDGE_RESERVE: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crossing {
    Around,
    Swim,
    Bridge,
    Boat,
}

/// What is known of the water in the way.
#[derive(Debug, Clone, Copy)]
pub struct Water {
    /// Blocks of water along the straight line.
    pub width: u32,
    /// Length of the way around by land, when there is one.
    pub around: Option<u32>,
    /// Straight-line distance to the far shore.
    pub direct: u32,
    pub blocks: u32,
    pub planks: u32,
}

/// Ticks of each way, `None` where it cannot be done.
pub fn estimates(w: &Water) -> [(Crossing, Option<f64>); 4] {
    let width = f64::from(w.width);
    let swim = f64::from(ticks_to_swim(width)) * if width > LONG_SWIM { 2.0 } else { 1.0 };
    [
        (Crossing::Around, w.around.map(|a| f64::from(a) * WALK)),
        (Crossing::Swim, Some(swim)),
        (
            Crossing::Bridge,
            (w.blocks >= w.width + BRIDGE_RESERVE).then_some(width * BRIDGE),
        ),
        (
            Crossing::Boat,
            (w.planks >= BOAT_PLANKS && w.width >= 30).then_some(BOAT_SETUP + width * BOAT),
        ),
    ]
}

/// Walk around when the detour is under twice the distance; else the quickest of the rest.
pub fn choose(w: &Water) -> Crossing {
    if w.around
        .is_some_and(|a| f64::from(a) < 2.0 * f64::from(w.direct.max(1)))
    {
        return Crossing::Around;
    }
    estimates(w)
        .into_iter()
        .filter(|(c, t)| *c != Crossing::Around && t.is_some())
        .filter(|(c, _)| *c != Crossing::Swim || w.width <= MAX_SWIM)
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map_or(Crossing::Around, |(c, _)| c)
}

/// Whether the cell is under water to the head (no air to breathe).
pub fn submerged(view: &View, c: Cell) -> bool {
    view(at((c.0, c.1 + 1, c.2))) == Some("water")
}

/// Why no way was found toward (tx, tz): water in the line, or ground that is not loaded.
pub fn why_stuck(view: &View, from: Cell, tx: i32, tz: i32) -> String {
    let (dx, dz) = ((tx - from.0).signum(), (tz - from.2).signum());
    let (mut wet, mut unknown) = (0, 0);
    for k in 1..=48 {
        let (x, z) = (from.0 + dx * k, from.2 + dz * k);
        let column: Vec<_> = (-3..=3).map(|d| view(at((x, from.1 + d, z)))).collect();
        if column.iter().all(Option::is_none) {
            unknown += 1;
        } else if column.contains(&Some("water")) {
            wet += 1;
        }
    }
    match (wet, unknown) {
        (w, _) if w >= 3 => {
            format!("water ahead ({w} wet blocks on the way to {tx} {tz}) and no way across it")
        }
        (_, u) if u >= 20 => "the ground ahead is not loaded".to_string(),
        _ => "no safe way found".to_string(),
    }
}
