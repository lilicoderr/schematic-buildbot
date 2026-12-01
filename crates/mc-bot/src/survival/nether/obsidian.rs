//! Where the ten obsidian blocks of a portal come from, chosen by cost: obsidian already
//! carried, obsidian lying about (ruined portals) mined with a diamond pickaxe, a lava pool
//! poured over with water and then mined, or the no-pickaxe route of casting every frame block
//! in place with buckets (`cast_frame`). Also the safety rules for pools, the fire needed to
//! light the frame and the check that the portal really lit. Pure; the executors reuse
//! `lava::plan_fluid_scoop`, `hazard` and `portal_build`. **Not live-tested.**

use super::frame::{inspect, Frame};
use super::hazard::{pos, safe_obsidian, safe_stand};
use super::lava::{fluid_aim, lava_reach};
use super::world::{is, View};
use crate::nav::Cell;
use crate::world::{BlockPos, Vec3};
use std::collections::BTreeMap;

/// Mining obsidian with a diamond pickaxe takes 9.4 s a block (vanilla).
pub const MINE_SECS: f64 = 9.4;
const WALK_SECS_PER_BLOCK: f64 = 0.25;
const NEEDED: i32 = 10;
/// Iron ingots in a bucket, and diamonds in a pickaxe.
const BUCKET_IRON: i32 = 3;
const PICK_DIAMONDS: i32 = 3;

/// Lava that is a source block (level 0). Flowing lava makes cobblestone, not obsidian.
pub fn lava_sources(v: &dyn View, pool: &[BlockPos]) -> Vec<BlockPos> {
    pool.iter().copied().filter(|&b| is(v, b, "lava") && v.fluid_level(b) == Some(0)).collect()
}

/// Pour the water bucket onto the lava source `source` from `stand`. The source turns to
/// obsidian and the bucket comes back empty (no water is left standing to pick up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pour {
    pub source: BlockPos,
    pub stand: Cell,
    pub aim: Vec3,
}

/// A view with some sources already turned to obsidian.
struct Poured<'a>(&'a dyn View, &'a [BlockPos]);

impl View for Poured<'_> {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        if self.1.contains(&p) { Some("obsidian") } else { self.0.block(p) }
    }
    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        if self.1.contains(&p) { None } else { self.0.fluid_level(p) }
    }
}

/// One pour: a source and a safe standing cell. Never adjacent to lava (`safe_stand`), never
/// inside or on anything any source of the pool could flood, and the aim must be visible.
pub fn plan_pour(v: &dyn View, pool: &[BlockPos], spread: i32) -> Option<Pour> {
    let sources: Vec<BlockPos> = lava_sources(v, pool).into_iter().take(64).collect();
    let reach = lava_reach(v, &sources, spread);
    for &source in &sources {
        for r in 2..=4i32 {
            for dx in -r..=r {
                for dz in -r..=r {
                    for dy in 1..=3 {
                        let stand = (source.x + dx, source.y + dy, source.z + dz);
                        let feet = pos(stand);
                        if dx.abs().max(dz.abs()) != r || !safe_stand(v, stand) {
                            continue;
                        }
                        if reach.contains(&feet) || reach.contains(&feet.below()) {
                            continue;
                        }
                        if let Some(aim) = fluid_aim(v, stand, source) {
                            return Some(Pour { source, stand, aim });
                        }
                    }
                }
            }
        }
    }
    None
}

/// Up to `count` pours, each on a different source, planned as if the earlier ones were done.
pub fn plan_pours(v: &dyn View, pool: &[BlockPos], spread: i32, count: usize) -> Vec<Pour> {
    let mut done: Vec<BlockPos> = Vec::new();
    let mut out = Vec::new();
    while out.len() < count {
        let Some(next) = plan_pour(&Poured(v, &done), pool, spread) else { break };
        done.push(next.source);
        out.push(next);
    }
    out
}

/// May this obsidian be mined and its drop collected without lava taking it or the bot?
pub fn mine_safe(v: &dyn View, p: BlockPos) -> bool {
    let lava_near = (-2..=2).any(|dx| {
        (-2..=2).any(|dz| {
            (-3..=1).any(|dy| {
                let q = BlockPos::new(p.x + dx, p.y + dy, p.z + dz);
                v.block(q).is_none_or(|n| n == "lava")
            })
        })
    });
    safe_obsidian(v, p) && !lava_near
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lit {
    /// The frame is incomplete or not lit yet.
    Unlit,
    Lit,
    /// Some interior cells hold a portal block, this many do not.
    Broken(usize),
}

/// A portal is lit only when every interior cell has changed to `nether_portal`.
pub fn lit_state(v: &dyn View, f: &Frame) -> Lit {
    let inside = f.interior();
    let portal = inside.iter().filter(|&&b| is(v, b, "nether_portal")).count();
    let st = inspect(v, f);
    let holes = inside.len() - portal + st.missing.len();
    if st.lit && st.missing.is_empty() {
        Lit::Lit
    } else if portal > 0 {
        Lit::Broken(holes)
    } else {
        Lit::Unlit
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireNeeds {
    pub iron_ingots: i32,
    pub flint: i32,
    /// Gravel still to dig (flint drops from 10 percent of gravel; a shovel only speeds it up).
    pub gravel: i32,
}

impl FireNeeds {
    pub fn gravel_is_cheap(&self) -> bool {
        self.gravel <= 30
    }
}

/// What is missing to craft one flint and steel (an ingot and a flint, shapeless).
pub fn fire_needs(iron_ingots: i32, flint: i32, gravel: i32) -> FireNeeds {
    let need_flint = (1 - flint).max(0);
    FireNeeds { iron_ingots: (1 - iron_ingots).max(0), flint: need_flint, gravel: (need_flint * 10 - gravel).max(0) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Ten obsidian are already in the inventory.
    Carry,
    /// Obsidian that exists (ruined portal, cast earlier): mine it.
    MineExisting,
    /// Pour water on source lava, then mine the result with a diamond pickaxe.
    PourAndMine,
    /// Cast each frame block in place from bucketed lava (no pickaxe).
    CastFrame,
}

/// What the bot has and what lies near it. `obsidian_dist` is 0 when the obsidian is carried.
#[derive(Debug, Clone, Copy)]
pub struct ObsidianCtx {
    pub diamond_pick: bool,
    pub diamonds: i32,
    pub buckets: i32,
    pub iron_ingots: i32,
    pub pool_sources: i32,
    pub pool_dist: i32,
    pub loose_obsidian: i32,
    pub obsidian_dist: i32,
}

/// Estimated seconds, or None when the route is not possible with what is at hand.
pub fn route_cost(r: Route, c: &ObsidianCtx) -> Option<f64> {
    let walk = |d: i32| f64::from(d) * WALK_SECS_PER_BLOCK;
    let pick = if c.diamond_pick { Some(0.0) } else if c.diamonds >= PICK_DIAMONDS { Some(30.0) } else { None };
    // buckets held, or iron to make them
    let buckets = |n: i32| {
        if c.buckets >= n {
            Some(0.0)
        } else if (n - c.buckets) * BUCKET_IRON <= c.iron_ingots {
            Some(20.0)
        } else {
            None
        }
    };
    let ten = f64::from(NEEDED);
    match r {
        Route::Carry => (c.loose_obsidian >= NEEDED && c.obsidian_dist == 0).then_some(0.0),
        Route::MineExisting => {
            if c.loose_obsidian < NEEDED {
                return None;
            }
            Some(pick? + walk(c.obsidian_dist) + ten * (MINE_SECS + 2.0))
        }
        Route::PourAndMine => {
            if c.pool_sources < NEEDED {
                return None;
            }
            Some(pick? + buckets(1)? + walk(c.pool_dist) + ten * (6.0 + MINE_SECS + 2.0))
        }
        Route::CastFrame => {
            if c.pool_sources < NEEDED {
                return None;
            }
            // scoop, mould, pour lava, pour water, pick the water up; plus a platform
            Some(buckets(2)? + walk(c.pool_dist) * 2.0 + ten * 25.0 + 60.0)
        }
    }
}

/// The cheapest possible route.
pub fn choose_route(c: &ObsidianCtx) -> Option<Route> {
    [Route::Carry, Route::MineExisting, Route::PourAndMine, Route::CastFrame]
        .into_iter()
        .filter_map(|r| route_cost(r, c).map(|t| (r, t)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(r, _)| r)
}

/// Empty buckets the cast route needs: one is filled with water and one with lava at the pool
/// (`refill`). No water or lava bucket is listed, because the planner cannot make one.
pub const CAST_BUCKETS: u32 = 2;
/// Cobblestone the cast route places as its platform and backstops (`cast_frame`).
pub const CAST_TEMP_BLOCKS: u32 = 32;

/// The goal list for a route.
pub fn wanted_for(r: Route) -> BTreeMap<String, u32> {
    let mut m: BTreeMap<String, u32> = ["iron_helmet", "iron_chestplate", "iron_sword", "flint_and_steel", "golden_helmet"]
        .iter().map(|n| (n.to_string(), 1)).collect();
    let extra: &[(&str, u32)] = match r {
        Route::Carry => &[("obsidian", 10)],
        Route::MineExisting => &[("diamond_pickaxe", 1), ("obsidian", 10)],
        Route::PourAndMine => &[("diamond_pickaxe", 1), ("water_bucket", 1), ("obsidian", 10)],
        Route::CastFrame => &[("bucket", CAST_BUCKETS), ("cobblestone", CAST_TEMP_BLOCKS)],
    };
    m.extend(extra.iter().map(|&(k, n)| (k.to_string(), n)));
    m
}
