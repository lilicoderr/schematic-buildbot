//! The bow in a fight: when to shoot, whom, and when to put it away. Pure decision logic over the
//! [`View`]; the Fighter turns [`Decision::Shoot`] into use-item hold and release packets.

use super::escape::retreat_path;
use super::mobdata;
use super::mobs::{Hostile, MobKind};
use super::ranged::{self, Hand, Step};
use super::sight::{eye, visible_point};
use super::survive::archers_on;
use super::view::{Decision, View, Why};
use crate::nav::feet_cell;

/// Farthest target worth an arrow.
const SHOT_RANGE: f64 = 40.0;
/// Too close to draw at all.
const MIN_RANGE: f64 = 2.5;
/// A melee mob this close while the bow is out: step back first.
const KITE_RANGE: f64 = 5.0;

/// The type id a Hostile stands for (only for the kinds the table knows by id).
pub fn type_id(m: &Hostile) -> i32 {
    match m.kind() {
        MobKind::Zombie => 124,
        MobKind::Skeleton => 91,
        MobKind::Creeper => 23,
        MobKind::Spider => 100,
        MobKind::Other(t) => t,
    }
}

/// Mobs that would hit the bot in melee and that are fair game (not neutral and unprovoked).
pub fn melee_threats<'a>(v: &'a View) -> impl Iterator<Item = &'a Hostile> {
    v.mobs.iter().filter(|m| {
        let id = type_id(m);
        mobdata::profile(id).is_some_and(|p| p.reach > 0.0 && (!p.neutral || m.aggressive))
    })
}

pub fn nearest_melee(v: &View) -> Option<f64> {
    melee_threats(v).map(|m| v.feet.dist(m.pos)).min_by(f64::total_cmp)
}

pub fn wants_bow(v: &View) -> bool {
    let hand = if v.bow.in_hand { Hand::Bow } else { Hand::Sword };
    super::supply::bow_wanted(v) && ranged::choose_hand(hand, nearest_melee(v), v.bow.have, v.bow.arrows) == Hand::Bow
}

/// Shoot the most urgent target that is in the open, or kite away from melee mobs first.
pub fn shoot(v: &View, targets: &[&Hostile]) -> Option<Decision> {
    if !wants_bow(v) {
        return None;
    }
    let melee = nearest_melee(v).unwrap_or(f64::MAX);
    // a skeleton's arrow is coming and the shield is the answer, not a bow of our own
    if v.bow.drawn == 0 && v.me.shield && archers_on(v, v.feet).first().is_some_and(|a| a.drawing) {
        return None;
    }
    if v.bow.drawn == 0 && melee < KITE_RANGE {
        if let Some(path) = retreat_path(v.grid, feet_cell(v.feet), v.mobs, 5).filter(|p| p.len() > 1) {
            let face = targets.first().map(|m| m.center());
            return Some(Decision::Move { path, face, sprint: false, why: Why::Kite });
        }
    }
    let e = eye(v.feet);
    let speed = ranged::arrow_speed(ranged::FULL_DRAW)?;
    for m in targets {
        let d = v.feet.dist(m.pos);
        // creatures that are not provoked are left alone, and so is anything too near or far
        if !(MIN_RANGE..=SHOT_RANGE).contains(&d) || !fair_game(m) || !super::supply::worth_arrow(v.bow.arrows, m) {
            continue;
        }
        let Some(point) = visible_point(v.grid, v.feet, m) else { continue };
        let Some(aim) = ranged::solve(e, point, m.vel, speed) else { continue };
        let has_line = ranged::path_clear(v.grid, e, &aim, speed);
        return match ranged::step(v.bow.drawn, has_line, melee) {
            Step::Draw => Some(Decision::Shoot { yaw: aim.yaw, pitch: aim.pitch, release: false }),
            Step::Release => Some(Decision::Shoot { yaw: aim.yaw, pitch: aim.pitch, release: true }),
            Step::Cancel | Step::BackOff => None,
        };
    }
    None
}

fn fair_game(m: &Hostile) -> bool {
    let id = type_id(m);
    mobdata::may_shoot(id, m.aggressive) && ranged::may_aim_at(id)
}
