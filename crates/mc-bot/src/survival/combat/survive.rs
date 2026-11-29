//! The decisions that come before attacking: blasts, running away, eating and walling in.

use super::deadend::is_dead_end;
use super::escape::{escape_path, nearest, passable, retreat_path};
use super::field::{at, near_drop, Flood};
use super::grid::Kind;
use super::mobs::{Hostile, MobKind, BOW_RANGE, FUSE_TICKS, SWELL_CANCEL};
use super::sight::mob_sees;
use super::threat::{estimate, Verdict, ARMOURED};
use super::view::{Decision, Memory, View, Why};
use crate::nav::{cell_feet, feet_cell, Cell};
use crate::world::Vec3;

/// Blocks needed to close a cell: eight around, a step and the roof.
pub const WALL_IN_BLOCKS: i32 = 10;

fn run(path: Vec<Cell>, why: Why) -> Decision {
    Decision::Move { path, face: None, sprint: true, why }
}

/// In lava, fire or water: make for the nearest dry floor. The usual routes cannot say how,
/// since every cell beside lava is closed to them, the way out included.
pub fn get_out(v: &View) -> Option<Decision> {
    let (x, y, z) = (v.feet.x.floor() as i32, (v.feet.y + 0.01).floor() as i32, v.feet.z.floor() as i32);
    let here: Cell = (x, y, z);
    if !matches!(at(v.grid, here, 0), Kind::Hazard | Kind::Water) {
        return None;
    }
    let dry = |c: Cell| {
        at(v.grid, c, -1).is_solid() && at(v.grid, c, 0) == Kind::Air && at(v.grid, c, 1) == Kind::Air
    };
    let goal = (-4..=4)
        .flat_map(|dx| (-4..=4).flat_map(move |dz| (0..=1).map(move |dy| (x + dx, y + dy, z + dz))))
        .filter(|&c| dry(c))
        .min_by(|a, b| {
            let cost = |c: &Cell| cell_feet(*c).dist(v.feet);
            cost(a).total_cmp(&cost(b))
        })?;
    Some(run(vec![here, goal], Why::GetOut))
}

/// A swelling creeper within blast range: get beyond its cancel distance, else face it with
/// the shield.
pub fn blast(v: &View) -> Option<Decision> {
    let c = v
        .mobs
        .iter()
        .filter(|m| m.kind() == MobKind::Creeper && m.swelling && v.feet.dist(m.pos) < SWELL_CANCEL + 0.5)
        .max_by_key(|m| m.swell_ticks)?;
    let from = feet_cell(v.feet);
    let d = v.feet.horiz_dist(c.pos);
    let time = f64::from(FUSE_TICKS - c.swell_ticks) / 20.0;
    // sprinting covers about 5.4 blocks a second
    let can_outrun = d + 5.4 * time > SWELL_CANCEL;
    if v.me.shield && (!can_outrun && c.swell_ticks < FUSE_TICKS - 6) {
        return Some(Decision::Block { face: c.center(), path: Vec::new() });
    }
    let alone = std::slice::from_ref(c);
    match retreat_path(v.grid, from, v.mobs, 14).or_else(|| retreat_path(v.grid, from, alone, 14)) {
        Some(path) => Some(run(path, Why::Blast)),
        None if v.me.shield => Some(Decision::Block { face: c.center(), path: Vec::new() }),
        None => None,
    }
}

/// Run when the fight cannot be won; wall in when there is nowhere to run.
pub fn flee(v: &View, mem: &mut Memory) -> Option<Decision> {
    let verdict = estimate(v.me, v.mobs, v.feet);
    let from = feet_cell(v.feet);
    let close = nearest(from, v.mobs);
    // once fleeing, only stop when healthy enough or well away
    mem.fleeing = verdict == Verdict::Flee || (mem.fleeing && close < 24.0 && v.me.health < 12.0);
    if !mem.fleeing && verdict == Verdict::Careful && trapped_early(v, from, close) {
        return Some(Decision::WallIn);
    }
    if !mem.fleeing {
        return None;
    }
    if let Some(path) = retreat_path(v.grid, from, v.mobs, 20).or_else(|| escape_path(v.grid, from, v.mobs)) {
        let gain = path.last().map_or(0.0, |c| nearest(*c, v.mobs));
        if gain > close + 1.0 {
            return Some(run(path, Why::Flee));
        }
    }
    if v.blocks >= WALL_IN_BLOCKS && escape_path(v.grid, from, v.mobs).is_none() {
        return Some(Decision::WallIn);
    }
    None
}

/// Blocks cannot go where a mob stands: this much room is needed to close the cell.
const WALL_ROOM: f64 = 2.5;

/// Outnumbered, unarmoured and with no way out: close the cell while the mobs are still too far
/// off to be in the way. Waiting until the fight is lost is too late for that.
fn trapped_early(v: &View, from: Cell, close: f64) -> bool {
    v.me.armor_points < ARMOURED
        && v.blocks >= WALL_IN_BLOCKS
        && (WALL_ROOM..WALL_ALARM).contains(&close)
        && escape_path(v.grid, from, v.mobs).is_none()
}

const WALL_ALARM: f64 = 12.0;

/// A mob this near can knock the bot over a nearby edge before it has moved away.
const EDGE_REACH: f64 = 6.0;

/// Fighting next to a cliff or lava ends with one hit: move to the nearest cell away from it.
pub fn off_edge(v: &View) -> Option<Decision> {
    let from = feet_cell(v.feet);
    let pushed = v.mobs.iter().any(|m| m.kind() != MobKind::Skeleton && v.feet.dist(m.pos) < EDGE_REACH);
    if !pushed || !near_drop(v.grid, from) {
        return None;
    }
    let inland = |mobs: &[Hostile]| {
        let flood = Flood::run(v.grid, from, 10, &|c| passable(from, c, mobs));
        let goal = flood.order.iter().copied().find(|&c| !near_drop(v.grid, c) && !is_dead_end(v.grid, c));
        goal.map(|c| flood.path(c))
    };
    // getting past a mob beats staying on the edge
    inland(v.mobs).or_else(|| inland(&[])).map(|path| run(path, Why::Edge))
}

/// Eat when nothing can reach the bot during the 1.6 seconds it takes.
pub fn eat(v: &View) -> Option<Decision> {
    let hungry = v.me.food <= 6 || (v.me.food < 20 && v.me.health < 14.0) || v.me.food < 15;
    if !v.has_food || !hungry {
        return None;
    }
    let safe = v.mobs.iter().all(|m| {
        let d = v.feet.dist(m.pos);
        match m.kind() {
            MobKind::Skeleton => d > BOW_RANGE + 3.0 || !mob_sees(v.grid, m, v.feet),
            _ => d > 4.0 + m.kind().speed() * 1.8,
        }
    });
    safe.then_some(Decision::Eat)
}

/// Skeletons that see the bot within bow range, the longest-drawing first.
pub fn archers_on<'a>(v: &'a View, feet: Vec3) -> Vec<&'a Hostile> {
    let mut out: Vec<&Hostile> = v
        .mobs
        .iter()
        .filter(|m| m.kind() == MobKind::Skeleton && feet.dist(m.pos) < BOW_RANGE + 3.0 && mob_sees(v.grid, m, feet))
        .collect();
    out.sort_by_key(|m| (!m.drawing, -m.draw_ticks, (feet.dist(m.pos) * 10.0) as i32));
    out
}
