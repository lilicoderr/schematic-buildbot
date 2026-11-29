//! The decisions that come before attacking: blasts, running away, eating and walling in.

use super::escape::{escape_path, nearest, retreat_path};
use super::mobs::{Hostile, MobKind, BOW_RANGE, FUSE_TICKS, SWELL_CANCEL};
use super::sight::mob_sees;
use super::threat::{estimate, Verdict};
use super::view::{Decision, Memory, View, Why};
use crate::nav::{feet_cell, Cell};
use crate::world::Vec3;

/// Blocks needed to close a cell: eight around, a step and the roof.
pub const WALL_IN_BLOCKS: i32 = 10;

fn run(path: Vec<Cell>, why: Why) -> Decision {
    Decision::Move { path, face: None, sprint: true, why }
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
    // archers alone are weak up close: with a shield and health they are closed in on, not run from
    if v.me.shield && v.me.health >= 8.0 && v.mobs.iter().all(|m| m.kind() == MobKind::Skeleton) {
        mem.fleeing = false;
        return None;
    }
    let verdict = estimate(v.me, v.mobs, v.feet);
    let from = feet_cell(v.feet);
    let close = nearest(from, v.mobs);
    // once fleeing, only stop when healthy enough or well away
    mem.fleeing = verdict == Verdict::Flee || (mem.fleeing && close < 24.0 && v.me.health < 12.0);
    if !mem.fleeing {
        return None;
    }
    // away from archers, the way that is shot at least: never across their lines of fire
    let shot_at = archers_on(v, v.feet).len() as u32;
    if shot_at > 0 {
        if let Some((path, _)) = super::exposure::quiet_route(v, 9).filter(|r| r.1 < shot_at) {
            return Some(run(path, Why::Flee));
        }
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

/// Eat when nothing can reach the bot during the 1.6 seconds it takes.
pub fn eat(v: &View) -> Option<Decision> {
    (needs_food(v) && safe_to_eat(v, v.feet)).then_some(Decision::Eat)
}

/// Food in the pack and a reason to eat it.
pub fn needs_food(v: &View) -> bool {
    v.has_food && (v.me.food <= 6 || (v.me.food < 20 && v.me.health < 14.0) || v.me.food < 15)
}

/// A skeleton this far away cannot get into bow range during a meal, seen or not.
pub const EAT_FAR: f64 = BOW_RANGE + 8.0;
/// Unseen archers must be this far: a meal lets a skeleton walk about 4.5 blocks.
pub const EAT_HIDDEN: f64 = BOW_RANGE + 5.0;

/// Whether a 1.6 second meal at `feet` is safe: archers out of range AND out of sight (or far
/// enough not to arrive), no creeper near or swelling, no melee mob able to reach.
pub fn safe_to_eat(v: &View, feet: Vec3) -> bool {
    v.mobs.iter().all(|m| {
        let d = feet.dist(m.pos);
        match m.kind() {
            MobKind::Skeleton => d > EAT_FAR || (d > EAT_HIDDEN && !mob_sees(v.grid, m, feet)),
            MobKind::Creeper => !m.swelling && d > SWELL_CANCEL + 1.0,
            _ => d > 4.0 + m.kind().speed() * 1.8,
        }
    })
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
