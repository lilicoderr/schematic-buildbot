//! Finding lava pools and fortresses in what the server has sent, and a bounded exploration
//! that walks safe legs toward hints (computed from a seed the user gave) or in a square
//! spiral until something is seen.

use super::body::NetherBody;
use super::travel::{travel_until, Guard};
use super::world::{is, View};
use crate::nav::Cell;
use crate::survival::act::error::{fail, Result};
use crate::world::BlockPos;
use std::collections::HashSet;

pub const MAX_RADIUS: i32 = 64;
const MAX_HITS: usize = 20_000;
/// Spacing of exploration waypoints; below what a 32 block search sees from each.
const SPACING: i32 = 40;
pub const MAX_WAYPOINTS: usize = 49;

/// Every block within `radius` (sideways) and the height band that `wanted` accepts.
pub fn scan(v: &dyn View, centre: Cell, radius: i32, band: (i32, i32), wanted: &dyn Fn(BlockPos, &str) -> bool) -> Vec<BlockPos> {
    let r = radius.clamp(0, MAX_RADIUS);
    let mut out = Vec::new();
    for x in centre.0 - r..=centre.0 + r {
        for z in centre.2 - r..=centre.2 + r {
            for y in band.0..=band.1.min(band.0 + 128) {
                let p = BlockPos::new(x, y, z);
                if v.block(p).is_some_and(|n| wanted(p, n)) {
                    out.push(p);
                    if out.len() >= MAX_HITS {
                        return out;
                    }
                }
            }
        }
    }
    out
}

/// Groups of `blocks` that touch within `gap` blocks along every axis.
pub fn clusters(blocks: &[BlockPos], gap: i32) -> Vec<Vec<BlockPos>> {
    let gap = gap.clamp(1, 4);
    let mut left: HashSet<BlockPos> = blocks.iter().copied().collect();
    let mut out = Vec::new();
    for &seed in blocks {
        if !left.remove(&seed) {
            continue;
        }
        let mut group = vec![seed];
        let mut next = 0;
        while next < group.len() {
            let c = group[next];
            next += 1;
            for dx in -gap..=gap {
                for dy in -gap..=gap {
                    for dz in -gap..=gap {
                        let n = BlockPos::new(c.x + dx, c.y + dy, c.z + dz);
                        if left.remove(&n) {
                            group.push(n);
                        }
                    }
                }
            }
        }
        out.push(group);
    }
    out
}

fn distance(a: BlockPos, c: Cell) -> i64 {
    i64::from((a.x - c.0).abs()) + i64::from((a.y - c.1).abs()) + i64::from((a.z - c.2).abs())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LavaPool {
    /// The source blocks (buckets this pool can fill), nearest first.
    pub sources: Vec<BlockPos>,
}

/// Lava pools with at least `min_sources` source blocks, nearest first. Flowing lava does not
/// count.
pub fn lava_pools(v: &dyn View, centre: Cell, radius: i32, band: (i32, i32), min_sources: usize) -> Vec<LavaPool> {
    let sources = scan(v, centre, radius, band, &|p, n| n == "lava" && v.fluid_level(p) == Some(0));
    let mut pools: Vec<LavaPool> = clusters(&sources, 1)
        .into_iter()
        .filter(|g| g.len() >= min_sources.max(1))
        .map(|mut g| {
            g.sort_by_key(|&p| (distance(p, centre), p.x, p.y, p.z));
            LavaPool { sources: g }
        })
        .collect();
    pools.sort_by_key(|pool| distance(pool.sources[0], centre));
    pools
}

fn is_fortress_block(name: &str) -> bool {
    matches!(name, "nether_bricks" | "nether_brick_fence" | "nether_brick_stairs" | "nether_brick_slab" | "nether_wart")
}

/// Fewer fortress blocks than this in one group is rubble or somebody's decoration.
pub const MIN_FORTRESS_BLOCKS: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sighting {
    /// The block of the structure nearest to the searcher.
    pub nearest: BlockPos,
    pub blocks: usize,
    /// A blaze spawner was among the loaded blocks.
    pub spawner: Option<BlockPos>,
}

/// What looks like a fortress. A player's nether brick build looks the same; the bot only
/// reports it and never breaks it.
pub fn find_fortress(v: &dyn View, centre: Cell, radius: i32, band: (i32, i32)) -> Option<Sighting> {
    let hits = scan(v, centre, radius, band, &|_, n| is_fortress_block(n));
    let group = clusters(&hits, 3).into_iter().filter(|g| g.len() >= MIN_FORTRESS_BLOCKS).min_by_key(|g| {
        g.iter().map(|&p| distance(p, centre)).min().unwrap_or(i64::MAX)
    })?;
    let nearest = *group.iter().min_by_key(|&&p| distance(p, centre))?;
    let spawner = scan(v, centre, radius, band, &|p, _| is(v, p, "spawner")).first().copied();
    Some(Sighting { nearest, blocks: group.len(), spawner })
}

/// The hints first, then a square spiral around `from`, at most [`MAX_WAYPOINTS`] in all.
pub fn waypoints(from: (i32, i32), hints: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = hints.iter().copied().take(MAX_WAYPOINTS).collect();
    for ring in 1..=3i32 {
        for i in -ring..=ring {
            for j in -ring..=ring {
                if i.abs().max(j.abs()) == ring && out.len() < MAX_WAYPOINTS {
                    out.push((from.0.saturating_add(i * SPACING), from.1.saturating_add(j * SPACING)));
                }
            }
        }
    }
    out
}

/// Walk from waypoint to waypoint until `look` reports something. A waypoint that cannot be
/// reached safely is skipped; an error from the guard ends the search.
pub fn explore<T>(
    body: &mut dyn NetherBody,
    hints: &[(i32, i32)],
    look: &mut dyn FnMut(&dyn NetherBody) -> Option<T>,
    guard: &mut Guard,
) -> Result<Option<T>> {
    let start = body.cell();
    for (x, z) in waypoints((start.0, start.2), hints) {
        if let Some(found) = look(&*body) {
            return Ok(Some(found));
        }
        let mut stopped = None;
        let mut watched = |b: &mut dyn NetherBody| {
            guard(b).inspect_err(|e| stopped = Some(e.to_string()))
        };
        let target = (x, body.cell().1, z);
        let near = |c: Cell| i64::from(c.0 - x).abs() <= 12 && i64::from(c.2 - z).abs() <= 12;
        let walked = travel_until(body, target, &near, &mut watched);
        if let (Err(e), Some(_)) = (walked, stopped) {
            return Err(e);
        }
    }
    Ok(look(&*body))
}

/// Where a Nether enderman search stands between calls: the warped forest seen (or remembered),
/// the origin of the spiral and how far along it the search is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnderSearch {
    pub clue: Option<Cell>,
    pub origin: Option<Cell>,
    pub waypoint: i32,
}

/// Spacing of the enderman spiral, in blocks.
pub const ENDER_LEG: i32 = 40;
/// Sideways reach of the warped forest look.
pub const CLUE_RADIUS: i32 = 48;
/// Stop a walk when a hostile (not an enderman) is this close.
pub const HOSTILE_STOP: f64 = 10.0;
/// Entity type ids: enderman 33 (the only mob this search hunts for).
pub const ENDERMAN_ID: i32 = 33;

/// One leg of the enderman search in the Nether: walk toward a warped forest clue when one is in
/// view or remembered, else to the next point of a square spiral around the origin. No day or
/// night gating: the Nether has no day. Walks are lava-aware ([`travel_until`]) and stop early
/// when an enderman comes into sight or a hostile gets close (`Ok(())`, so the caller looks again).
pub fn seek_enders(body: &mut dyn NetherBody, state: &mut EnderSearch) -> Result<()> {
    let feet = body.cell();
    let origin = *state.origin.get_or_insert(feet);
    let clue = crate::survival::run::endermen::warped_clue(&|p| body.block(BlockPos::new(p.0, p.1, p.2)), feet, CLUE_RADIUS, feet.1 + 12, feet.1 - 24);
    if let Some(c) = clue {
        state.clue = Some(c);
    }
    let (target, arrived): (Cell, Box<dyn Fn(Cell) -> bool>) = match state.clue {
        Some(at) if (at.0 - feet.0).abs() + (at.2 - feet.2).abs() > 6 => (at, Box::new(move |c: Cell| (c.0 - at.0).abs() + (c.2 - at.2).abs() <= 6)),
        _ => {
            state.clue = None;
            state.waypoint += 1;
            let (x, z) = crate::survival::run::explore::spiral(state.waypoint);
            let (x, z) = (origin.0 + x * ENDER_LEG, origin.2 + z * ENDER_LEG);
            ((x, feet.1, z), Box::new(move |c: Cell| (c.0 - x).abs() <= 12 && (c.2 - z).abs() <= 12))
        }
    };
    let mut stopped = false;
    let mut guard = |b: &mut dyn NetherBody| -> Result<()> {
        let seen = b.mobs_near();
        if seen.iter().any(|&(id, _)| id == ENDERMAN_ID) {
            stopped = true;
            return fail("an enderman is in sight");
        }
        if seen.iter().any(|&(id, d)| id != ENDERMAN_ID && d < HOSTILE_STOP) {
            stopped = true;
            return fail("a hostile is close");
        }
        Ok(())
    };
    match travel_until(body, target, &*arrived, &mut guard) {
        Ok(()) => Ok(()),
        Err(_) if stopped => Ok(()),
        Err(e) => Err(e),
    }
}
