//! The decision, made afresh every tick from what the bot can see.

use super::dodge::{arrival, dodge_or_block, flight_ticks, Arrow, Evade, HOLD_AFTER, RAISE_LEAD};
use super::escape::{nearest, retreat_path};
use super::gear::sweep_safe;
use super::mobs::{Hostile, MobKind, BOW_DRAW_TICKS, FUSE_TICKS};
use super::position::{approach, break_out, cover_from_archers, take_spot};
use super::sight::{hit_point, mob_sees};
use super::spot::{backed, choose};
use super::survive::{archers_on, blast, flee};
use super::threat::{estimate, priority, Verdict};
use super::view::{Decision, Memory, View, Why};
use crate::nav::feet_cell;
use crate::world::Vec3;

/// Mobs farther than this are not part of the fight.
pub const ENGAGE: f64 = 24.0;
/// A creeper starts to swell inside 3 blocks; the bot stays outside this.
const CREEPER_STANDOFF: f64 = 3.15;
/// A creeper this close gets the whole attention.
const CREEPER_CLOSE: f64 = 6.0;
const CROWD_CLOSE: f64 = 4.0;
/// A melee mob this much nearer than its reach is stepped away from while the weapon recharges.
const AWAY_MARGIN: f64 = 1.2;
/// This many archers in sight is no fight: take cover behind the shield instead.
const ARCHER_CROWD: usize = 5;
/// Decisions of taking cover before the bot goes after the archers anyway.
const COVER_PATIENCE: u32 = 80;
/// Without a shield, under this health, one archer's line of sight is broken before any approach.
const LOW_HEALTH: f32 = 8.0;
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
pub(super) fn strike(v: &View, targets: &[&Hostile]) -> Option<Decision> {
    // a swing needs the sword in hand: with the bow out it is taken up first
    if !v.charged() || v.bow.in_hand {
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

/// Where the shield looks: the archer already in focus, else `first`.
fn focus_point(v: &View, mem: &mut Memory, first: &Hostile) -> Vec3 {
    super::ring::face_for(v, mem, &super::ring::incoming(v)).unwrap_or_else(|| first.center())
}

/// The melee mob nearest to the bot that is touching it, if any.
fn touching<'a>(v: &View, targets: &[&'a Hostile]) -> Option<&'a Hostile> {
    targets.iter().copied().filter(|m| m.in_melee_of(v.feet, 0.9)).min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))
}

/// Skeletons: cover from a group of them; one archer is met by the arrow rules ([`evade`]) and
/// closed in on between shots.
fn archery(v: &View, mem: &mut Memory) -> Option<Decision> {
    let archers = archers_on(v, v.feet);
    let first = archers.first()?;
    if v.mobs.iter().any(|m| m.in_melee_of(v.feet, 0.6)) {
        return None;
    }
    // no shield and hurt: out of the archer's sight first (the approach, zigzagging, comes after)
    if !v.me.shield && v.me.health < LOW_HEALTH && mem.cover_ticks < COVER_PATIENCE {
        if let Some(path) = cover_from_archers(v) {
            mem.spot = None;
            mem.cover_ticks += 1;
            return Some(Decision::Move { path, face: Some(focus_point(v, mem, first)), sprint: false, why: Why::Cover });
        }
    }
    // ducking in and out forever never ends the fight: out of patience, close in
    if archers.len() >= 2 && mem.cover_ticks < COVER_PATIENCE {
        if let Some(path) = cover_from_archers(v) {
            mem.spot = None;
            mem.cover_ticks += 1;
            return Some(if v.me.shield && mem.arrow_hold > 0 {
                Decision::Block { face: focus_point(v, mem, first), path }
            } else {
                Decision::Move { path, face: Some(focus_point(v, mem, first)), sprint: false, why: Why::Cover }
            });
        }
    }
    // the shield is lowered only to strike; a charged weapon may dash the last blocks unshielded
    // while no arrow is flying and the next one is still far from loosed
    let flying = !first.drawing && mem.arrow_hold > 0;
    let dash = v.charged() && v.feet.dist(first.pos) < 4.5 && !flying && !(first.drawing && first.draw_ticks > BOW_DRAW_TICKS - 8);
    let incoming = archers.len() >= 2 && (archers.iter().any(|a| a.drawing) || mem.arrow_hold > 0);
    if !v.me.shield || !incoming || dash {
        return None;
    }
    Some(Decision::Block { face: focus_point(v, mem, first), path: approach(v, first).unwrap_or_default() })
}

/// Bring the arrow timers up to date and judge them: where the nearest arrow comes from, what to
/// do about it (blocking only: no sidestep).
fn track_arrows(v: &View, mem: &mut Memory) -> (Evade, Option<Vec3>) {
    mem.arrow_hold = mem.arrow_hold.saturating_sub(1);
    mem.arrow = mem.arrow.and_then(|(t, p)| (t > 1).then_some((t - 1, p)));
    let mut list: Vec<(Arrow, Vec3)> = Vec::new();
    for a in archers_on(v, v.feet).iter().filter(|a| a.drawing) {
        let d = v.feet.dist(a.pos);
        if a.draw_ticks >= BOW_DRAW_TICKS - 1 && mem.arrow.is_none() {
            // about to loose: from here on the arrow is counted as flying
            mem.arrow = Some((flight_ticks(d) + 1, a.pos));
        } else if !(a.draw_ticks >= BOW_DRAW_TICKS - 1 && mem.arrow.is_some_and(|(_, p)| p == a.pos)) {
            list.push((Arrow { arrival: arrival(a.draw_ticks, d), flight: flight_ticks(d) }, a.pos));
        }
    }
    if let Some((t, p)) = mem.arrow {
        list.push((Arrow { arrival: t, flight: t }, p));
    }
    list.sort_by_key(|l| l.0.arrival);
    let from = list.first().map(|l| l.1);
    let arrows: Vec<Arrow> = list.iter().map(|l| l.0).collect();
    let mut verdict = dodge_or_block(&arrows, false, v.me.shield);
    // several archers cannot be timed one by one: the shield is up from the first draw, and
    // `archery` closes in behind it
    let archers = archers_on(v, v.feet);
    if archers.len() >= 2 {
        verdict = Evade::Wait;
        if let Some(i) = super::ring::incoming(v).first().filter(|i| i.arrives <= RAISE_LEAD) {
            mem.arrow_hold = mem.arrow_hold.max((i.arrives.max(0) + HOLD_AFTER) as u32);
        }
    }
    if verdict == Evade::Block {
        let hold = (arrows[0].arrival.max(0) + HOLD_AFTER) as u32;
        mem.arrow_hold = mem.arrow_hold.max(hold);
    }
    (verdict, from)
}

/// Out of the arrow's line, or the shield up just before it lands and a little after.
fn evade(v: &View, mem: &Memory, verdict: Evade, from: Option<Vec3>) -> Option<Decision> {
    if archers_on(v, v.feet).len() >= 2 {
        return None;
    }
    let from = from.or_else(|| archers_on(v, v.feet).first().map(|a| a.pos))?;
    let face = Vec3::new(from.x, from.y + 1.0, from.z);
    match verdict {
        Evade::Block => Some(Decision::Block { face, path: Vec::new() }),
        _ if mem.arrow_hold > 0 && v.me.shield => Some(Decision::Block { face, path: Vec::new() }),
        _ => None,
    }
}

/// One shield against several threats: a crowd of archers is met by walking to cover, and a
/// creeper close in with an arrow about to land is blocked with the shield turned so that both
/// lie in front (it stops the blast as well as the arrow).
fn guard(v: &View, mem: &mut Memory, targets: &[&Hostile]) -> Option<Decision> {
    let archers = archers_on(v, v.feet);
    let active = mem.arrow_hold > 0;
    if v.me.shield && archers.len() >= ARCHER_CROWD {
        let nearest_archer = archers.iter().min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))?;
        // a swing that can land comes first: the crowd thins one archer at a time
        if v.charged() && hit_point(v.grid, v.feet, nearest_archer).is_some() {
            return None;
        }
        let face = archers[0].center();
        // cover if there is some, by the way that is shot at least; else close in on the nearest
        let route = super::exposure::quiet_route(v, 9).filter(|r| r.1 + 1 < archers.len() as u32).map(|r| r.0);
        let path = route.or_else(|| approach(v, nearest_archer)).filter(|p| p.len() > 1)?;
        return Some(if active {
            Decision::Block { face, path }
        } else {
            Decision::Move { path, face: Some(face), sprint: false, why: Why::Cover }
        });
    }
    if !v.me.shield || !active {
        return None;
    }
    let creeper = v.mobs.iter().filter(|m| m.kind() == MobKind::Creeper && v.feet.horiz_dist(m.pos) < CREEPER_CLOSE).min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))?;
    let archer = archers.first()?;
    // enough health and few melee mobs: stand behind the shield rather than run from the blast
    let melee = targets.iter().filter(|m| matches!(m.kind(), MobKind::Zombie | MobKind::Spider) && v.feet.dist(m.pos) < CROWD_CLOSE).count();
    if v.me.health < 6.0 || melee > 1 {
        return None;
    }
    if creeper.swelling {
        // hold on until just after the blast
        mem.arrow_hold = mem.arrow_hold.max((FUSE_TICKS - creeper.swell_ticks).max(0) as u32 + HOLD_AFTER as u32);
    }
    let unit = |to: Vec3| {
        let (dx, dz) = (to.x - v.feet.x, to.z - v.feet.z);
        let l = dx.hypot(dz).max(1e-9);
        (dx / l, dz / l)
    };
    let (a, b) = (unit(creeper.pos), unit(archer.pos));
    let (sx, sz) = (a.0 + b.0, a.1 + b.1);
    // two threats on opposite sides cannot both be covered: the blast is the bigger one
    let face = if sx.hypot(sz) < 0.3 { creeper.center() } else { Vec3::new(v.feet.x + sx * 3.0, creeper.center().y, v.feet.z + sz * 3.0) };
    Some(Decision::Block { face, path: Vec::new() })
}

/// Out of the way of arrows (dodge_move.rs), unless something else has the bot's attention: a
/// melee mob close, a swelling creeper, a shelter or an escape in progress.
fn dodge(v: &View, mem: &mut Memory) -> Option<Decision> {
    let busy = v.mobs.iter().any(|m| m.kind() != MobKind::Skeleton && v.feet.dist(m.pos) < 4.0) || v.bow.in_hand || v.bow.drawn > 0;
    // hurt without a shield: the way out of the archer's sight (archery) comes before any sidestep
    let hurt_bare = !v.me.shield && v.me.health < LOW_HEALTH;
    if busy || hurt_bare || mem.shelter_cell.is_some() || mem.escaping || mem.window.is_some() || v.eating > 0 {
        return None;
    }
    let near = archers_on(v, v.feet).first().map(|a| a.pos);
    // a drawing archer too close to be walked out of (and too far to be reached before it looses)
    // is backed away from: an arrow at point-blank range cannot be dodged
    if !v.me.shield || !mem.dodge_first.0 {
        if let Some(a) = archers_on(v, v.feet).into_iter().filter(|a| a.drawing).find(|a| {
            let d = v.feet.horiz_dist(a.pos);
            d < 7.0 && (d - 3.0) / 0.21 > f64::from(BOW_DRAW_TICKS - a.draw_ticks - 1)
        }) {
            let (dx, dz) = (v.feet.x - a.pos.x, v.feet.z - a.pos.z);
            let l = dx.hypot(dz).max(1e-9);
            return Some(Decision::Dodge { walk: (dx / l * 0.28, dz / l * 0.28), jump: false, face: Some(Vec3::new(a.pos.x, a.pos.y + 1.6, a.pos.z)) });
        }
    }
    let s = super::dodge_move::step(v, mem, near)?;
    Some(Decision::Dodge { walk: s.walk, jump: s.jump, face: near.map(|p| Vec3::new(p.x, p.y + 1.6, p.z)) })
}

pub fn decide(v: &View, mem: &mut Memory) -> Decision {
    if v.eating > 0 {
        return super::block_tactics::meal(v);
    }
    let targets = ranked(v);
    let Some(&top) = targets.first() else {
        *mem = Memory::default();
        return super::special::decide_special(v).unwrap_or(Decision::Done);
    };
    if let Some(d) = dodge(v, mem) {
        mem.spot = None;
        return d;
    }
    if let Some(d) = super::ring::step(v, mem, &targets) {
        mem.spot = None;
        return d;
    }
    if let Some(d) = super::planb::step(v, &mut mem.planb) {
        mem.spot = None;
        mem.phase = "planb";
        return d;
    }
    if let Some(d) = super::ring::cover(v, mem) {
        mem.spot = None;
        return d;
    }
    let (verdict, from) = track_arrows(v, mem);
    if let Some(d) = guard(v, mem, &targets) {
        mem.spot = None;
        return d;
    }
    if let Some(d) = blast(v) {
        mem.spot = None;
        return d;
    }
    if let Some(d) = evade(v, mem, verdict, from) {
        return d;
    }
    if let Some(d) = super::shelter::step(v, mem) {
        return d;
    }
    if let Some(d) = super::supply_live::withdraw(v, &targets) {
        mem.spot = None;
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
    if let Some(m) = targets.iter().copied().filter(|m| m.in_melee_of(v.feet, AWAY_MARGIN)).min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos))) {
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
            return Decision::Hold { face: touching(v, &targets).map_or(top.center(), |m| m.center()) };
        }
    }
    if v.charged() || v.feet.dist(top.pos) > 5.0 {
        if let Some(path) = approach(v, top) {
            return Decision::Move { path, face: None, sprint: false, why: Why::Approach };
        }
    }
    Decision::Hold { face: touching(v, &targets).map_or(top.center(), |m| m.center()) }
}
