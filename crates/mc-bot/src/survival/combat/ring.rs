//! Skeletons alone (a ring of archers): projectiles are met by blocking only. The shield goes
//! up shortly before the first arrival (its warm-up plus slack), faces the arrow that lands
//! first and stays a few ticks after; in between the bot runs at the nearest archer and strikes.

use super::dodge::{arrival, HOLD_AFTER, RAISE_LEAD};
use super::mobs::{Hostile, MobKind, BOW_DRAW_TICKS};
use super::position::approach;
use super::projectile::{arrival_within, position_after};
use super::survive::archers_on;
use super::view::{Decision, Memory, View, Why};
use crate::world::Vec3;

/// Below this health the older rules (flee, wall, eat) decide.
const MIN_HEALTH: f32 = 8.0;
/// The faced arrival is kept while it lands no later than the first (a tie); any arrival
/// that is sooner turns the shield, since a later one would be taken.
const TURN_MARGIN: i32 = 0;
/// Blocks put between the bot and the archers in one fight.
const LINE_BLOCKS: u32 = 3;

/// Sideways distance at which a passing arrow still counts: the bot walks about two blocks
/// during a flight.
const WALK_REACH: f64 = 1.6;

/// A projectile on its way: ticks until it lands, and where it comes from.
#[derive(Debug, Clone, Copy)]
pub struct Incoming {
    pub arrives: i32,
    pub from: Vec3,
}

/// Arrows in flight (from the tracked entities) and the arrows of archers still drawing, the
/// soonest first.
pub fn incoming(v: &View) -> Vec<Incoming> {
    incoming_within(v, WALK_REACH)
}

/// Behind the raised shield the bot hardly moves: only arrows that really come at it count.
const BLOCK_REACH: f64 = 0.8;

/// [`incoming`] with the sideways reach at which a passing arrow still counts.
pub fn incoming_within(v: &View, reach: f64) -> Vec<Incoming> {
    let mut out: Vec<Incoming> =
        v.projectiles.iter().filter_map(|p| arrival_within(p, v.feet, reach).map(|t| Incoming { arrives: t, from: position_after(p, t - 1) })).collect();
    for a in archers_on(v, v.feet).iter().filter(|a| a.drawing && a.draw_ticks <= BOW_DRAW_TICKS) {
        out.push(Incoming { arrives: arrival(a.draw_ticks, v.feet.dist(a.pos)), from: a.pos });
    }
    out.sort_by_key(|i| i.arrives);
    out
}

/// Ticks the shield stays up after a landing: none for arrows (it drops at once), a few for the
/// volleys of blazes and ghasts, which follow one another closer than the raise delay.
fn hold_after(v: &View) -> i32 {
    if v.projectiles.iter().any(|p| p.kind == super::projectile::Kind::Fireball) {
        6
    } else {
        HOLD_AFTER
    }
}

fn bearing(feet: Vec3, p: Vec3) -> (f64, f64) {
    let (dx, dz) = (p.x - feet.x, p.z - feet.z);
    let l = dx.hypot(dz).max(1e-9);
    (dx / l, dz / l)
}

/// Where the shield looks: the arrival that comes first. The one faced before is kept unless
/// another is clearly sooner, so that two close arrivals do not make it flip.
pub fn face_for(v: &View, mem: &mut Memory, list: &[Incoming]) -> Option<Vec3> {
    let first = list.first()?;
    let kept = mem.focus.and_then(|f| {
        let (fx, fz) = bearing(v.feet, f);
        list.iter().find(|i| {
            let (ix, iz) = bearing(v.feet, i.from);
            ix * fx + iz * fz > 0.9 && i.arrives <= first.arrives + TURN_MARGIN
        })
    });
    let at = kept.unwrap_or(first).from;
    mem.focus = Some(at);
    Some(Vec3::new(at.x, at.y + 1.0, at.z))
}

fn nearest<'a>(v: &View, targets: &[&'a Hostile]) -> Option<&'a Hostile> {
    targets.iter().copied().min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))
}

/// Whether the fight is archers and nothing else.
pub fn archers_only(v: &View) -> bool {
    v.mobs.iter().all(|m| m.kind() == MobKind::Skeleton || v.feet.dist(m.pos) > super::tactics::ENGAGE)
}

pub fn step(v: &View, mem: &mut Memory, targets: &[&Hostile]) -> Option<Decision> {
    if !v.me.shield || (v.bow.have && v.bow.arrows > 0) || mem.shelter_cell.is_some() || mem.escaping || mem.window.is_some() || v.me.health < MIN_HEALTH || v.eating > 0 || super::survive::needs_food(v) || !archers_only(v) || v.mobs.iter().any(|m| m.in_melee_of(v.feet, 0.6)) {
        return None;
    }
    let nearest = nearest(v, targets)?;
    mem.arrow_hold = mem.arrow_hold.saturating_sub(1);
    let list = incoming_within(v, if mem.arrow_hold > 0 { BLOCK_REACH } else { WALK_REACH });
    if let Some(i) = list.first().filter(|i| i.arrives <= RAISE_LEAD) {
        mem.arrow_hold = mem.arrow_hold.max((i.arrives.max(0) + hold_after(v)) as u32);
    }
    if mem.arrow_hold > 0 {
        let face = face_for(v, mem, &list).or_else(|| mem.focus.map(|f| Vec3::new(f.x, f.y + 1.0, f.z))).unwrap_or_else(|| nearest.center());
        // slowly on toward the nearest archer behind the shield
        return Some(Decision::Block { face, path: approach(v, nearest).unwrap_or_default() });
    }
    mem.focus = None;
    // no arrow for a while: cut the lines of fire of a crowd, else strike or run at the nearest
    let seen = archers_on(v, v.feet).len();
    if seen >= 3 && v.mobs.iter().all(|m| v.feet.dist(m.pos) > 3.5) && mem.placed_count < LINE_BLOCKS && list.first().is_none_or(|i| i.arrives > RAISE_LEAD + 6) {
        if let Some(d) = super::block_tactics::wall_up(v, mem) {
            return Some(d);
        }
    }
    if let Some(d) = super::tactics::strike(v, targets) {
        return Some(d);
    }
    let path = approach(v, nearest)?;
    Some(Decision::Move { path, face: None, sprint: true, why: Why::Approach })
}

/// The shield for arrows in any fight that is not archers alone (zombies, creepers about):
/// up just before an arrival, facing the arrow that lands first, unless a melee mob is on the
/// bot or a creeper swells (those have their own rules).
pub fn cover(v: &View, mem: &mut Memory) -> Option<Decision> {
    let busy = v.mobs.iter().any(|m| (m.kind() != MobKind::Skeleton && v.feet.dist(m.pos) < 2.5) || (m.kind() == MobKind::Creeper && m.swelling));
    if !v.me.shield || busy || v.eating > 0 || mem.shelter_cell.is_some() || mem.escaping || mem.window.is_some() || (v.bow.have && v.bow.arrows > 0) {
        return None;
    }
    mem.arrow_hold = mem.arrow_hold.saturating_sub(1);
    let list = incoming_within(v, if mem.arrow_hold > 0 { BLOCK_REACH } else { WALK_REACH });
    if let Some(i) = list.first().filter(|i| i.arrives <= RAISE_LEAD) {
        mem.arrow_hold = mem.arrow_hold.max((i.arrives.max(0) + hold_after(v)) as u32);
    }
    if mem.arrow_hold == 0 {
        return None;
    }
    let face = face_for(v, mem, &list).or_else(|| mem.focus.map(|f| Vec3::new(f.x, f.y + 1.0, f.z)))?;
    Some(Decision::Block { face, path: Vec::new() })
}
