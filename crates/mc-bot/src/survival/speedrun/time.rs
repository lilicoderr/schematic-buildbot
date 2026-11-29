//! A clock for the whole run, standard against speedrun, in seconds. Only the kit stage comes
//! from the planner (`plan::time::estimate`); the other stages are flat allowances written
//! down here as constants, because there is no live data yet (**unverified**, see the report in
//! the PR). The numbers are for comparison, not promises.

use super::route::{eyes_needed, nether_shortcut, WALK_BPS, PORTAL_OVERHEAD_SECS};
use crate::survival::goal::Goal;
use crate::survival::plan::{plan, time::estimate, Inventory};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// `--goal dragon`: diamond kit, barter first, bow and crystals, overland to the stronghold.
    Standard,
    /// `--goal speedrun`; `bed` is the optional bed strike in the End.
    Speedrun { bed: bool },
}

/// Average blocks from the Overworld origin to the nearest stronghold of the first ring.
pub const STRONGHOLD_BLOCKS: f64 = 2000.0;
/// Bridging in the Nether at the `Max` bridge mode (blocks per second).
pub const NETHER_BPS: f64 = 5.6;

/// Seconds the kit takes from an empty inventory (gather, craft, smelt with overlap).
pub fn kit_secs(p: Profile) -> f64 {
    let goal = match p {
        Profile::Standard => Goal::KillDragon,
        Profile::Speedrun { .. } => Goal::Speedrun,
    };
    let last = goal.stages(&Inventory::default(), Some(match p {
        Profile::Standard => crate::survival::goal::RESERVE,
        Profile::Speedrun { .. } => super::kit::RESERVE,
    })).pop().unwrap_or_default();
    let mut wanted = last;
    if matches!(p, Profile::Speedrun { .. }) {
        wanted.insert("stone_sword".into(), 1);
    }
    estimate(&plan(&wanted, &Inventory::default())).total
}

/// Extra kit seconds for the five beds (15 wool from sheep, 15 planks).
pub fn beds_secs() -> f64 {
    let want = [("white_bed".to_string(), super::bed::BEDS)].into_iter().collect();
    estimate(&plan(&want, &Inventory::default())).total
}

/// `(stage, seconds)` in run order.
pub fn stages(p: Profile) -> Vec<(&'static str, f64)> {
    let walk = STRONGHOLD_BLOCKS / WALK_BPS;
    let nether = PORTAL_OVERHEAD_SECS * 2.0 + STRONGHOLD_BLOCKS / 8.0 / NETHER_BPS;
    let eyes = f64::from(eyes_needed(false));
    match p {
        Profile::Standard => vec![
            ("kit", kit_secs(p)),
            ("portal", 150.0),                // find lava, pour, mine ten obsidian, build, light
            ("fortress", 600.0),              // walking and bridging to a fortress
            ("blaze rods", 240.0),            // 7 rods
            // ~250 ingots for 12 pearls: the barter attempt is spent, then endermen
            ("pearls", 180.0 + 12.0 * 45.0),
            ("stronghold", walk + 2.0 * 30.0 + 150.0), // overland, 2 throws, dig, portal room
            ("end", 600.0),                   // bow on crystals, sword on the perch
        ],
        Profile::Speedrun { bed } => vec![
            ("kit", kit_secs(p) + if bed { beds_secs() } else { 0.0 }),
            ("portal", 90.0),                 // cast frame, no mining
            ("fortress", 480.0),              // axis sweep; no bastion detour
            // the rods and the pearls are one trip: endermen in the warped forest on the way
            ("blaze rods", 8.0 * 30.0),
            ("pearls", eyes * 35.0),
            ("stronghold", walk.min(nether) + 30.0 + 120.0), // nether leg if shorter, 1 throw
            ("end", if bed { 180.0 } else { 540.0 }),
        ],
    }
}

pub fn total(p: Profile) -> f64 {
    stages(p).iter().map(|s| s.1).sum()
}

/// Whether the speedrun profile goes through the Nether for the stronghold leg.
pub fn uses_nether_leg() -> bool {
    nether_shortcut(STRONGHOLD_BLOCKS, NETHER_BPS)
}
