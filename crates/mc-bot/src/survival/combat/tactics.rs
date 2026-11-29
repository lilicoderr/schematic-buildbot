//! The decision, made afresh every tick from what the bot can see.

use super::escape::{nearest, retreat_path};
use super::gear::sweep_safe;
use super::mobs::{Hostile, MobKind, BOW_DRAW_TICKS};
use super::position::{approach, break_out, cover_from_archers, take_spot};
use super::sight::{hit_point, mob_sees};
use super::spot::{backed, choose};
use super::survive::{archers_on, blast, flee};
use super::threat::{estimate, priority, Verdict};
use super::view::{Decision, Memory, View, Why};
use crate::nav::feet_cell;

/// Mobs farther than this are not part of the fight.
pub const ENGAGE: f64 = 24.0;
/// A creeper starts to swell inside 3 blocks; the bot stays outside this.
const CREEPER_STANDOFF: f64 = 3.15;
/// A creeper this close gets the whole attention.
const CREEPER_CLOSE: f64 = 6.0;
const CROWD_CLOSE: f64 = 4.0;
/// A melee mob this much nearer than its reach is stepped away from while the weapon recharges.
const AWAY_MARGIN: f64 = 1.2;
/// Ticks of margin on top of the shield's warm-up before an arrow is loosed.
/// Blocks per tick an arrow flies.
const ARROW_SPEED: f64 = 1.6;
const ARROW_SLACK: i32 = 4;
/// Decisions of taking cover before the bot goes after the archers anyway.
const COVER_PATIENCE: u32 = 80;
/// The same for running out of a ring: after this, they are fought where they are.
const RING_PATIENCE: u32 = 100;

/// The mobs of the fight, most urgent first.
pub fn ranked<'a>(v: &'a View) -> Vec<&'a Hostile> {
    let mut out: Vec<(f64, &Hostile)> = v
        .mobs
        .iter()
        .filter(|m| v.feet.dist(m.pos) < ENGAGE && super::special::targetable(v, m))
        .map(|m| (priority(m, v.feet, mob_sees(v.grid, m, v.feet)), m))
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|p| p.1).collect()
}

/// The most urgent kind of mob that may legally and safely be hit right now; of that kind, the
/// most wounded one in reach, because only a kill thins a crowd.
fn strike(v: &View, targets: &[&Hostile]) -> Option<Decision> {
    if !v.charged() {
        return None;
    }
    let hittable: Vec<(&Hostile, crate::world::Vec3)> = targets
        .iter()
        .filter(|m| !v.sweeping || sweep_safe(m.pos, v.bystanders))
        .filter_map(|m| hit_point(v.grid, v.feet, m).map(|aim| (*m, aim)))
        .collect();
    let kind = hittable.first()?.0.kind();
    let (m, aim) = hittable.into_iter().filter(|h| h.0.kind() == kind).min_by(|a, b| a.0.health.total_cmp(&b.0.health))?;
    // a sprinting hit throws the mob back: more distance for the step away
    let sprint = kind != MobKind::Skeleton;
    Some(Decision::Strike { id: m.id(), aim, sprint, path: step_away(v, m) })
}

/// A melee mob this close would trade blows while the weapon recharges: swing, then walk away in
/// the same tick. Skeletons are not walked away from.
fn step_away(v: &View, m: &Hostile) -> Vec<crate::nav::Cell> {
    let close = match m.kind() {
        MobKind::Skeleton => false,
        MobKind::Creeper => v.feet.horiz_dist(m.pos) < CREEPER_STANDOFF + 1.0,
        _ => m.in_melee_of(v.feet, AWAY_MARGIN),
    };
    if !close {
        return Vec::new();
    }
    retreat_path(v.grid, feet_cell(v.feet), v.mobs, 4).filter(|p| p.len() > 1).unwrap_or_default()
}

fn back_off(v: &View, face: &Hostile, steps: u32) -> Option<Decision> {
    let path = retreat_path(v.grid, feet_cell(v.feet), v.mobs, steps)?;
    Some(Decision::Move { path, face: Some(face.center()), sprint: false, why: Why::Kite })
}

/// Hit and retreat: step in only with a charged weapon, never closer than the swelling range.
fn creeper(v: &View, c: &Hostile) -> Decision {
    let d = v.feet.horiz_dist(c.pos);
    let keep = if v.charged() { CREEPER_STANDOFF } else { 5.0 };
    if d < keep {
        if let Some(back) = back_off(v, c, 5) {
            return back;
        }
        if v.me.shield {
            return Decision::Block { face: c.center(), path: Vec::new() };
        }
    }
    // waiting with a wall behind leaves no room to back away
    if d < 9.0 && backed(v.grid, feet_cell(v.feet), std::slice::from_ref(c)) {
        if let Some(path) = choose(v.grid, feet_cell(v.feet), v.mobs, 10).filter(|p| p.len() > 1) {
            return Decision::Move { path, face: Some(c.center()), sprint: false, why: Why::Kite };
        }
    }
    if v.charged() && d > 4.2 {
        if let Some(path) = approach(v, c) {
            return Decision::Move { path, face: None, sprint: false, why: Why::Approach };
        }
    }
    Decision::Hold { face: c.center() }
}

/// Skeletons: one at a time, shield up while an arrow is coming, close in between shots.
fn archery(v: &View, mem: &mut Memory) -> Option<Decision> {
    let archers = archers_on(v, v.feet);
    let first = archers.first()?;
    // the shield goes up as the bow is drawn and stays up until the loosed arrow has landed
    if first.drawing {
        let flight = (v.feet.dist(first.pos) / ARROW_SPEED).ceil() as u32;
        mem.arrow_hold = flight + ARROW_SLACK as u32;
    } else {
        mem.arrow_hold = mem.arrow_hold.saturating_sub(1);
    }
    let incoming = first.drawing || mem.arrow_hold > 0;
    let pressed = v.mobs.iter().any(|m| m.in_melee_of(v.feet, 0.6));
    if pressed {
        return None;
    }
    // ducking in and out forever never ends the fight: out of patience, close in behind the shield
    if archers.len() >= 2 && mem.cover_ticks < COVER_PATIENCE {
        if let Some(path) = cover_from_archers(v) {
            mem.spot = None;
            mem.cover_ticks += 1;
            return Some(if v.me.shield && incoming {
                Decision::Block { face: first.center(), path }
            } else {
                Decision::Move { path, face: Some(first.center()), sprint: false, why: Why::Cover }
            });
        }
    }
    // the shield is lowered only to strike; a charged weapon may dash the last blocks unshielded
    // while no arrow is flying and the next one is still far from loosed
    let flying = !first.drawing && mem.arrow_hold > 0;
    let dash = v.charged() && v.feet.dist(first.pos) < 4.5 && !flying && !(first.drawing && first.draw_ticks > BOW_DRAW_TICKS - 8);
    if !v.me.shield || !incoming || dash {
        return None;
    }
    Some(Decision::Block { face: first.center(), path: approach(v, first).unwrap_or_default() })
}

pub fn decide(v: &View, mem: &mut Memory) -> Decision {
    let targets = ranked(v);
    let Some(&top) = targets.first() else {
        *mem = Memory::default();
        return super::special::decide_special(v).unwrap_or(Decision::Done);
    };
    if let Some(d) = blast(v) {
        mem.spot = None;
        return d;
    }
    if let Some(d) = super::shelter::step(v, mem) {
        return d;
    }
    if let Some(d) = flee(v, mem) {
        mem.spot = None;
        return d;
    }
    if let Some(d) = super::block_tactics::heal(v, mem) {
        return d;
    }
    if let Some(d) = super::special::decide_special(v) {
        mem.spot = None;
        return d;
    }
    if let Some(d) = strike(v, &targets) {
        (mem.cover_ticks, mem.ring_ticks) = (0, 0);
        return d;
    }
    if let Some(d) = super::block_tactics::funnel(v, mem) {
        return d;
    }
    if let Some(d) = super::block_tactics::fire_cover(v, mem) {
        return d;
    }
    if let Some(d) = super::bowplay::shoot(v, &targets) {
        return d;
    }
    if let Some(d) = archery(v, mem) {
        return d;
    }
    // a creeper still some way off must not make the bot ignore the mobs already on it
    let others_close = targets.iter().any(|m| m.kind() != MobKind::Creeper && v.feet.dist(m.pos) < CROWD_CLOSE);
    if top.kind() == MobKind::Creeper && (v.feet.horiz_dist(top.pos) < CREEPER_CLOSE || !others_close) {
        return creeper(v, top);
    }
    let from = feet_cell(v.feet);
    let crowd = targets.iter().filter(|m| m.kind() != MobKind::Skeleton && v.feet.dist(m.pos) < 12.0).count();
    let careful = estimate(v.me, v.mobs, v.feet) == Verdict::Careful;
    let defend = crowd >= 2 || (careful && crowd >= 1);
    if defend && mem.ring_ticks < RING_PATIENCE {
        if let Some(path) = break_out(v) {
            mem.spot = None;
            mem.ring_ticks += 1;
            return Decision::Move { path, face: None, sprint: true, why: Why::Kite };
        }
    }
    // too close with the weapon still charging: shield up, or step back without one
    if let Some(m) = targets.iter().find(|m| m.in_melee_of(v.feet, AWAY_MARGIN)) {
        // out of its reach before it swings, rather than trading blows
        if !v.charged() {
            if let Some(back) = back_off(v, m, 4) {
                return back;
            }
        }
        if v.me.shield {
            return Decision::Block { face: m.center(), path: Vec::new() };
        }
    }
    if defend {
        if let Some(path) = take_spot(v, mem) {
            if path.len() > 1 {
                let sprint = nearest(from, v.mobs) > 3.0;
                return Decision::Move { path, face: None, sprint, why: Why::TakeSpot };
            }
            // let them come to the wall
            return Decision::Hold { face: top.center() };
        }
    }
    if v.charged() || v.feet.dist(top.pos) > 5.0 {
        if let Some(path) = approach(v, top) {
            return Decision::Move { path, face: None, sprint: false, why: Why::Approach };
        }
    }
    Decision::Hold { face: top.center() }
}
