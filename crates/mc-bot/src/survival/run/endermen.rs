//! Ender pearls from endermen (1.21.1) and the choice between that and piglin bartering.
//! Ids: enderman 33, endermite 34 (PrismarineJS minecraft-data entities.json; 1.21.1 reuses the
//! 1.20.5 entity list). Entity data: enderman index 17 = screaming (angry), see the tracker.
//! Rules: only fight strong and healthy; stand under a roof two blocks up (a 2.9 tall enderman
//! cannot walk in) with at most one open side; never look at the head unless aggroing on
//! purpose; no fights in rain or near water (it teleports away). **Not live-tested.**

use super::body::{soft, Fail, Res};
use crate::nav::Cell;
use crate::survival::nether::barter;

pub const ENDERMAN: i32 = 33;
pub const ENDERMITE: i32 = 34;
/// Pearls per kill without Looting (0 or 1, even odds).
pub const PEARLS_PER_KILL: f64 = 0.5;
/// Height of an enderman's eyes above its feet: looking at this point angers it.
pub const EYE: f64 = 2.55;
pub const MIN_HEALTH: f32 = 16.0;
pub const WATER_RADIUS: i32 = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Ender {
    pub id: i32,
    /// Feet position in blocks.
    pub pos: (f64, f64, f64),
    pub angry: bool,
}

/// Kills to expect for `pearls` pearls (rounded up).
pub fn kills_for(pearls: u32) -> u32 {
    (f64::from(pearls) / PEARLS_PER_KILL).ceil() as u32
}

/// Whether a player at `eye` looking along `yaw`/`pitch` (degrees, Minecraft convention) stares at
/// the enderman's head: the vanilla test, dot(view, to_head) > 1 - 0.025 / distance.
pub fn stares_at(eye: (f64, f64, f64), yaw: f64, pitch: f64, e: &Ender) -> bool {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    let view = (-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos());
    let to = (e.pos.0 - eye.0, e.pos.1 + EYE - eye.1, e.pos.2 - eye.2);
    let d = (to.0 * to.0 + to.1 * to.1 + to.2 * to.2).sqrt();
    if d < 1e-6 {
        return true;
    }
    (view.0 * to.0 + view.1 * to.1 + view.2 * to.2) / d > 1.0 - 0.025 / d
}

/// The yaw and pitch that put the crosshair on the enderman's head.
pub fn aim_at_head(eye: (f64, f64, f64), e: &Ender) -> (f64, f64) {
    let (dx, dy, dz) = (e.pos.0 - eye.0, e.pos.1 + EYE - eye.1, e.pos.2 - eye.2);
    let yaw = (-dx).atan2(dz).to_degrees();
    let pitch = (-dy).atan2((dx * dx + dz * dz).sqrt()).to_degrees();
    (yaw, pitch)
}

/// Standing room with cover: feet and head free, a solid block at head+1, no water about, and at
/// most one of the four sides open to the sky or to a high room (so one enderman at a time).
/// `solid` and `water` look at a cell.
pub fn is_cover(solid: &dyn Fn(Cell) -> bool, water: &dyn Fn(Cell) -> bool, at: Cell) -> bool {
    let up = |c: Cell, dy: i32| (c.0, c.1 + dy, c.2);
    if solid(at) || solid(up(at, 1)) || !solid(up(at, 2)) || !solid((at.0, at.1 - 1, at.2)) {
        return false;
    }
    for dx in -WATER_RADIUS..=WATER_RADIUS {
        for dz in -WATER_RADIUS..=WATER_RADIUS {
            if (-1..=1).any(|dy| water((at.0 + dx, at.1 + dy, at.2 + dz))) {
                return false;
            }
        }
    }
    let open = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .filter(|(dx, dz)| {
            let n = (at.0 + dx, at.1, at.2 + dz);
            !solid(n) && !solid(up(n, 1)) && !solid(up(n, 2))
        })
        .count();
    open <= 1
}

/// Why a fight must not start.
pub fn refusal(health: f32, strong: bool, raining: bool) -> Option<&'static str> {
    if !strong {
        Some("not strong enough for endermen")
    } else if health < MIN_HEALTH {
        Some("too hurt for endermen")
    } else if raining {
        Some("rain makes endermen teleport")
    } else {
        None
    }
}

/// What the hunt needs from a player.
pub trait EnderBody {
    fn health(&self) -> f32;
    fn strong(&self) -> bool;
    fn raining(&self) -> bool;
    fn count(&self, item: &str) -> u32;
    /// Endermen in sight, nearest first.
    fn endermen(&self) -> Vec<Ender>;
    /// Walk to a cell where [`is_cover`] holds (build one if need be); false if none.
    fn take_cover(&mut self) -> Res<bool>;
    /// Look straight down: nothing to stare at.
    fn look_down(&mut self) -> Res<()>;
    /// Put the crosshair on the head of enderman `id` (from cover, on purpose).
    fn stare_at(&mut self, id: i32) -> Res<()>;
    /// Fight what comes for up to `millis`; true if something was hit.
    fn fight(&mut self, millis: u64) -> Res<bool>;
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()>;
    /// Look for endermen elsewhere (night on the surface, a warped forest).
    fn explore(&mut self) -> Res<()>;
    fn rest(&mut self, millis: u64) -> Res<()>;
}

const PATIENCE: u32 = 12;
/// Idle rounds spent waiting in cover before the search walks about.
const WAIT_ROUNDS: u32 = 4;
const WAIT_MS: u64 = 5_000;
/// Rounds spent resting off a refusal (rain, low health) before giving up.
const MAX_WAITS: u32 = 12;
const REFUSAL_WAIT_MS: u64 = 15_000;
const MAX_ROUNDS: u32 = 120;
const FIGHT_MS: u64 = 20_000;

/// Kill endermen from cover until `want` more pearls are carried.
pub fn hunt<B: EnderBody>(body: &mut B, want: u32) -> Res<u32> {
    let start = body.count("ender_pearl");
    let mut idle = 0;
    let mut waits = 0;
    for _ in 0..MAX_ROUNDS {
        let got = body.count("ender_pearl").saturating_sub(start);
        if got >= want {
            return Ok(got);
        }
        if let Some(why) = refusal(body.health(), body.strong(), body.raining()) {
            // rain passes and health comes back: take cover, rest and try again, but only for a
            // bounded time; a weak bot has no reason to wait
            waits += 1;
            if !body.strong() || waits > MAX_WAITS {
                body.look_down()?;
                return soft(why);
            }
            body.take_cover()?;
            body.look_down()?;
            body.rest(REFUSAL_WAIT_MS)?;
            continue;
        }
        let seen = body.endermen();
        let Some(near) = seen.first().cloned() else {
            // nothing in sight: count the round, then wait in cover before walking about. A
            // failed walk or search counts as an idle round too; it does not end the hunt
            idle += 1;
            if idle > PATIENCE {
                return soft("no endermen found");
            }
            if idle <= WAIT_ROUNDS && body.take_cover()? {
                body.look_down()?;
                body.rest(WAIT_MS)?;
            } else {
                body.look_down()?;
                match body.explore() {
                    Ok(()) | Err(Fail::Soft(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            continue;
        };
        idle = 0;
        if !body.take_cover()? {
            return soft("no cover with a low roof and no water");
        }
        // aggro on purpose, only while an enderman is not already coming
        if !near.angry {
            body.stare_at(near.id)?;
            body.rest(1500)?;
            body.look_down()?;
        }
        let hit = body.fight(FIGHT_MS)?;
        body.look_down()?;
        let _ = body.collect(&["ender_pearl"], 12.0);
        if !hit {
            body.rest(1000)?;
        }
    }
    soft("endermen hunting took too many rounds")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Barter,
    Hunt,
}

/// What the bot has and can reach, for [`choose_source`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    pub gold_ingots: u32,
    /// Piglins reachable (a Nether visit is possible and a bastion or crimson forest is known).
    pub piglins: bool,
    pub gold_armor: bool,
    /// Endermen about: night on the surface, or a warped forest.
    pub endermen: bool,
    pub strong: bool,
}

pub const TRADE_SECS: f64 = 7.0;
/// Mining and smelting one more ingot from nether gold ore or raw gold.
pub const INGOT_SECS: f64 = 15.0;
/// Finding one enderman, fighting it from cover and picking up.
pub const KILL_SECS: f64 = 90.0;
pub const NO_ARMOR_SECS: f64 = 4.0 * INGOT_SECS;

/// Seconds to get `pearls` by bartering with what is held.
pub fn barter_secs(pearls: u32, o: &Options) -> Option<f64> {
    if !o.piglins {
        return None;
    }
    let budget = barter::ingots_budget(pearls);
    let missing = budget.saturating_sub(o.gold_ingots);
    let armor = if o.gold_armor { 0.0 } else { NO_ARMOR_SECS };
    Some(f64::from(budget) * TRADE_SECS + f64::from(missing) * INGOT_SECS + armor)
}

/// Seconds to get `pearls` by hunting endermen (they must be about, and the bot strong).
pub fn hunt_secs(pearls: u32, o: &Options) -> Option<f64> {
    (o.endermen && o.strong).then(|| f64::from(kills_for(pearls)) * KILL_SECS)
}

/// Barter or hunt for `pearls`: the cheaper one that is possible; barter on a tie (no fight).
pub fn choose_source(pearls: u32, o: &Options) -> Option<Source> {
    match (barter_secs(pearls, o), hunt_secs(pearls, o)) {
        (Some(b), Some(h)) => Some(if b <= h { Source::Barter } else { Source::Hunt }),
        (Some(_), None) => Some(Source::Barter),
        (None, Some(_)) => Some(Source::Hunt),
        (None, None) => None,
    }
}

/// A tunnel dug into a hillside that ends in cover: the cells to break in the order they are
/// broken (foot and head of each step) and the cell to stand in at the end.
#[derive(Debug, Clone, PartialEq)]
pub struct Tunnel {
    pub dig: Vec<Cell>,
    pub stand: Cell,
    pub steps: Vec<Cell>,
}

/// A two-deep, two-high tunnel from `at` in some horizontal direction through ground that is
/// `diggable` (solid, not falling, nothing liquid behind) and ends in [`is_cover`].
pub fn tunnel_plan(solid: &dyn Fn(Cell) -> bool, water: &dyn Fn(Cell) -> bool, diggable: &dyn Fn(Cell) -> bool, at: Cell) -> Option<Tunnel> {
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let cell = |d: i32, dy: i32| (at.0 + dx * d, at.1 + dy, at.2 + dz * d);
        let dig: Vec<Cell> = (1..=2).flat_map(|d| [cell(d, 0), cell(d, 1)]).collect();
        if !dig.iter().all(|c| solid(*c) && diggable(*c)) || !solid(cell(3, 0)) || !solid(cell(3, 1)) {
            continue;
        }
        let dug = |c: Cell| solid(c) && !dig.contains(&c);
        if is_cover(&dug, water, cell(2, 0)) {
            return Some(Tunnel { stand: cell(2, 0), steps: vec![cell(1, 0), cell(2, 0)], dig });
        }
    }
    None
}

/// Blocks whose presence says "warped forest" (a Nether biome with the densest endermen).
pub const WARPED: [&str; 4] = ["warped_nylium", "warped_wart_block", "warped_stem", "warped_fungus"];

pub fn is_warped(name: &str) -> bool {
    WARPED.contains(&name)
}

/// The nearest warped-forest block in a coarse sample (every fourth column, `radius` out, from
/// `top` down to `bottom`), or `None`. Unloaded chunks read as `None` and are skipped.
pub fn warped_clue(block: &dyn Fn(Cell) -> Option<&'static str>, from: Cell, radius: i32, top: i32, bottom: i32) -> Option<Cell> {
    let mut best: Option<(i32, Cell)> = None;
    for dx in (-radius..=radius).step_by(4) {
        for dz in (-radius..=radius).step_by(4) {
            for y in (bottom..=top).rev() {
                let c = (from.0 + dx, y, from.2 + dz);
                if block(c).is_some_and(is_warped) {
                    let d = dx.abs() + dz.abs();
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, c));
                    }
                    break;
                }
            }
        }
    }
    best.map(|b| b.1)
}
