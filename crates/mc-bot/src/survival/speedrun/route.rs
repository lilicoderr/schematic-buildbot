//! Pure route decisions of the speedrun: where the first iron comes from, how the portal is
//! made, whether to barter, how many rods and pearls to fetch and whether to cross the
//! Overworld through the Nether (1 block there is 8 here).

use crate::survival::nether::barter::{ingots_expected, pearls_per_trade};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IronSource {
    /// Chests of a shipwreck, village or buried treasure already seen.
    Structure,
    /// Iron ore showing at the surface or in a ravine.
    Visible,
    /// Nothing seen: a branch tunnel at y 16.
    Branch,
}

pub fn iron_source(structure_seen: bool, ore_visible: u32) -> IronSource {
    if structure_seen { IronSource::Structure } else if ore_visible >= 3 { IronSource::Visible } else { IronSource::Branch }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalRoute {
    /// A ruined portal seen: only the missing obsidian is replaced (carry, or cast).
    RuinedPortal,
    /// Lava pool near spawn: water-on-lava casting, no diamond pickaxe.
    Cast,
    /// Nothing near: keep gathering and look around before the iron is done.
    Search,
}

pub fn portal_route(ruined_portal_seen: bool, lava_pool_sources: u32, has_water_bucket_iron: bool) -> PortalRoute {
    if ruined_portal_seen { PortalRoute::RuinedPortal } else if lava_pool_sources >= 4 && has_water_bucket_iron { PortalRoute::Cast } else { PortalRoute::Search }
}

/// Bartering for pearls only pays when the gold is already in hand or its ore is at the door:
/// one trade is one ingot and gives about 0.065 pearls, so a dozen pearls cost ~250 ingots with
/// a margin. Endermen (warped forest) are the default.
pub fn barter_for_pearls(pearls_wanted: u32, gold_ingots: u32) -> bool {
    pearls_wanted > 0 && gold_ingots >= ingots_expected(pearls_wanted) && pearls_per_trade() * f64::from(gold_ingots) >= f64::from(pearls_wanted)
}

/// Eyes to craft: 12 frames plus throws (3 blind, 1 when the seed says where the stronghold is).
pub fn eyes_needed(seed_known: bool) -> u32 {
    12 + if seed_known { 1 } else { 3 }
}

/// What still has to be fetched in the Nether for `eyes` eyes: one pearl and half a rod each
/// (a rod makes two powder), minus what is carried. Frames that come already filled are not
/// counted on, since they cannot be known before arriving.
pub fn fetch(eyes: u32, pearls: u32, rods: u32, powder: u32) -> (u32, u32) {
    let rods_total = ((eyes + 1) / 2).saturating_sub(powder / 2);
    (rods_total.saturating_sub(rods), eyes.saturating_sub(pearls))
}

/// Seconds spent per block walked (flat sprint, no jumping) and bridging at max speed.
pub const WALK_BPS: f64 = 5.6;
/// Building, lighting, stepping through and 2 portal waits, each way (~).
pub const PORTAL_OVERHEAD_SECS: f64 = 45.0;

/// Whether crossing `blocks` Overworld blocks through the Nether (8x shorter, bridging gaps at
/// `nether_bps`) beats walking them. The Nether leg also needs a second portal.
pub fn nether_shortcut(blocks: f64, nether_bps: f64) -> bool {
    let overworld = blocks / WALK_BPS;
    let nether = PORTAL_OVERHEAD_SECS * 2.0 + blocks / 8.0 / nether_bps;
    nether < overworld
}

/// Where the stronghold ring is, from the Nether side: the first eye thrown from the portal's
/// Overworld exit gives a direction; the ring sits 1280..2816 blocks from 0,0 (ring 1, the
/// nearest 3 strongholds), so a portal built at x/8, z/8 of the estimate lands within ~100.
pub fn nether_target(overworld_x: i32, overworld_z: i32) -> (i32, i32) {
    (overworld_x.div_euclid(8), overworld_z.div_euclid(8))
}
