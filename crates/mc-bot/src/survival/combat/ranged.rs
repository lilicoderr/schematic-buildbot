//! Bow handling as pure logic: charge, arrow ballistics with lead, the draw/release/kite/switch
//! state machine. Vanilla 1.21.1: full charge 20 ticks, speed 3.0, drag 0.99, gravity 0.05.

use super::grid::Grid;
use super::mobdata;
use crate::world::{BlockPos, Vec3};

pub const FULL_DRAW: i32 = 20;
const MIN_DRAW: i32 = 3;
pub const GRAVITY: f64 = 0.05;
pub const DRAG: f64 = 0.99;
/// A melee mob this close makes the sword the better tool.
pub const SWITCH_TO_SWORD: f64 = 3.0;
/// The bow comes back out once melee mobs are farther than this (hysteresis).
pub const SWITCH_TO_BOW: f64 = 6.0;

/// Arrow speed in blocks per tick for a draw of `ticks`, `None` when too weak to release.
pub fn arrow_speed(ticks: i32) -> Option<f64> {
    if ticks < MIN_DRAW {
        return None;
    }
    let t = f64::from(ticks) / f64::from(FULL_DRAW);
    Some(((t * t + 2.0 * t) / 3.0).min(1.0) * 3.0)
}

/// Never aim at anything that is not a known hostile mob: players above all.
pub fn may_aim_at(type_id: i32) -> bool {
    mobdata::profile(type_id).is_some()
}

/// Flight of an arrow launched with elevation `elev` (radians, up positive) toward `dist` blocks
/// of horizontal distance: (height gained on arrival, ticks), `None` if it never gets there.
fn flight(speed: f64, elev: f64, dist: f64) -> Option<(f64, f64)> {
    let (mut h, mut y) = (0.0, 0.0);
    let (mut vh, mut vy) = (speed * elev.cos(), speed * elev.sin());
    for tick in 1..=300 {
        let (before, before_y) = (h, y);
        h += vh;
        y += vy;
        vh *= DRAG;
        vy = vy * DRAG - GRAVITY;
        if h >= dist {
            let f = (dist - before) / (h - before);
            return Some((before_y + (y - before_y) * f, f64::from(tick) - 1.0 + f));
        }
        if vh < 0.01 {
            break;
        }
    }
    None
}

/// Lowest elevation (direct shot) that hits height `dy` at distance `dist`.
fn elevation(speed: f64, dist: f64, dy: f64) -> Option<(f64, f64)> {
    let (mut lo, mut hi) = (-1.2_f64, 0.8_f64);
    let err = |e: f64| flight(speed, e, dist).map(|(h, t)| (h - dy, t));
    err(hi)?;
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        match err(mid) {
            Some((e, _)) if e < 0.0 => lo = mid,
            _ => hi = mid,
        }
    }
    let e = (lo + hi) / 2.0;
    let (miss, t) = err(e)?;
    (miss.abs() < 0.25).then_some((e, t))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    pub yaw: f32,
    pub pitch: f32,
    /// Ticks the arrow flies.
    pub flight: f64,
    /// Where the arrow is meant to arrive.
    pub point: Vec3,
}

fn yaw_pitch(dx: f64, dz: f64, elev: f64) -> (f32, f32) {
    ((-dx).atan2(dz).to_degrees() as f32, (-elev).to_degrees() as f32)
}

/// Aim from `eye` at `target` moving with `vel` (blocks per tick), with gravity and lead.
pub fn solve(eye: Vec3, target: Vec3, vel: Vec3, speed: f64) -> Option<Aim> {
    let mut t = 0.0;
    let mut result = None;
    for _ in 0..6 {
        let p = Vec3::new(target.x + vel.x * t, target.y + vel.y * t, target.z + vel.z * t);
        let (dx, dz) = (p.x - eye.x, p.z - eye.z);
        let dist = dx.hypot(dz).max(0.01);
        let (e, ft) = elevation(speed, dist, p.y - eye.y)?;
        let (yaw, pitch) = yaw_pitch(dx, dz, e);
        result = Some(Aim { yaw, pitch, flight: ft, point: p });
        if (ft - t).abs() < 0.05 {
            break;
        }
        t = ft;
    }
    result
}

fn launch(aim: &Aim, speed: f64) -> Vec3 {
    launch_dir(aim.yaw, aim.pitch, speed)
}

/// Launch velocity for a look direction.
pub fn launch_dir(yaw: f32, pitch: f32, speed: f64) -> Vec3 {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    Vec3::new(-y.sin() * p.cos() * speed, -p.sin() * speed, y.cos() * p.cos() * speed)
}

/// The arrow's parabola from `eye` is free of solid blocks until it arrives.
pub fn path_clear(grid: &dyn Grid, eye: Vec3, aim: &Aim, speed: f64) -> bool {
    let mut v = launch(aim, speed);
    let mut p = eye;
    for _ in 0..(aim.flight.ceil() as i32).max(1) {
        let n = Vec3::new(p.x + v.x, p.y + v.y, p.z + v.z);
        let steps = (p.dist(n) / 0.25).ceil().max(1.0) as i32;
        for i in 1..=steps {
            let f = f64::from(i) / f64::from(steps);
            let q = Vec3::new(p.x + (n.x - p.x) * f, p.y + (n.y - p.y) * f, p.z + (n.z - p.z) * f);
            let b = BlockPos::new(q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
            if grid.kind(b).is_solid() {
                return false;
            }
        }
        p = n;
        v = Vec3::new(v.x * DRAG, v.y * DRAG - GRAVITY, v.z * DRAG);
    }
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Sword,
    Bow,
}

/// Sword or bow, with hysteresis so it does not flicker at the border.
pub fn choose_hand(current: Hand, nearest_melee: Option<f64>, have_bow: bool, arrows: i32) -> Hand {
    if !have_bow || arrows <= 0 {
        return Hand::Sword;
    }
    match (current, nearest_melee) {
        (_, None) => Hand::Bow,
        (Hand::Bow, Some(d)) if d < SWITCH_TO_SWORD => Hand::Sword,
        (Hand::Sword, Some(d)) if d > SWITCH_TO_BOW => Hand::Bow,
        (h, _) => h,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Hold the use-item button (keep drawing).
    Draw,
    /// Let go of the button now: the arrow leaves.
    Release,
    /// Lower the bow without shooting (no line, or melee mob too close).
    Cancel,
    /// Not drawing and nothing to shoot yet: back off along the escape route first.
    BackOff,
}

/// One tick of the shooting loop. `drawn` is ticks held so far (0 = not drawing).
pub fn step(drawn: i32, has_line: bool, nearest_melee: f64) -> Step {
    if nearest_melee < SWITCH_TO_SWORD || !has_line {
        return if drawn > 0 { Step::Cancel } else { Step::BackOff };
    }
    if drawn >= FULL_DRAW { Step::Release } else { Step::Draw }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::{Kind, TestGrid};

    /// Replay the arrow tick by tick and return the closest approach to `goal`.
    fn miss(eye: Vec3, a: &Aim, speed: f64, goal: Vec3) -> f64 {
        let mut v = launch(a, speed);
        let mut at = eye;
        let mut best = f64::MAX;
        for _ in 0..200 {
            for i in 1..=20 {
                let f = f64::from(i) / 20.0;
                best = best.min(Vec3::new(at.x + v.x * f, at.y + v.y * f, at.z + v.z * f).dist(goal));
            }
            at = Vec3::new(at.x + v.x, at.y + v.y, at.z + v.z);
            v = Vec3::new(v.x * DRAG, v.y * DRAG - GRAVITY, v.z * DRAG);
        }
        best
    }

    #[test]
    fn charge_curve_matches_vanilla() {
        assert_eq!(arrow_speed(2), None);
        assert!((arrow_speed(20).unwrap() - 3.0).abs() < 1e-9);
        assert!((arrow_speed(40).unwrap() - 3.0).abs() < 1e-9);
        assert!(arrow_speed(10).unwrap() < arrow_speed(15).unwrap());
    }

    #[test]
    fn gravity_is_compensated_at_range() {
        let eye = Vec3::new(0.0, 1.6, 0.0);
        let goal = Vec3::new(0.0, 1.6, 30.0);
        let a = solve(eye, goal, Vec3::new(0.0, 0.0, 0.0), 3.0).unwrap();
        assert!(a.pitch < 0.0, "must aim above the target, pitch {}", a.pitch);
        assert!(miss(eye, &a, 3.0, goal) < 0.4);
    }

    #[test]
    fn a_walking_target_is_led() {
        let eye = Vec3::new(0.0, 1.6, 0.0);
        let goal = Vec3::new(10.0, 1.0, 20.0);
        let vel = Vec3::new(-0.2, 0.0, 0.0);
        let a = solve(eye, goal, vel, 3.0).unwrap();
        let at_hit = Vec3::new(goal.x + vel.x * a.flight, goal.y, goal.z);
        assert!(a.point.x < goal.x, "lead goes ahead of the mob");
        assert!(miss(eye, &a, 3.0, at_hit) < 0.5);
    }

    #[test]
    fn players_are_never_aimed_at() {
        assert!(!may_aim_at(128));
        assert!(may_aim_at(91) && may_aim_at(23));
    }

    #[test]
    fn a_wall_blocks_the_arrow() {
        let mut g = TestGrid::flat(0);
        let eye = Vec3::new(0.5, 1.6, 0.5);
        let a = solve(eye, Vec3::new(0.5, 1.0, 12.5), Vec3::new(0.0, 0.0, 0.0), 3.0).unwrap();
        assert!(path_clear(&g, eye, &a, 3.0));
        g.fill((-2, 1, 6), (3, 3, 6), Kind::Solid);
        assert!(!path_clear(&g, eye, &a, 3.0));
    }

    #[test]
    fn full_draw_then_release_and_cancel_when_mobs_close() {
        assert_eq!(step(0, true, 10.0), Step::Draw);
        assert_eq!(step(19, true, 10.0), Step::Draw);
        assert_eq!(step(20, true, 10.0), Step::Release);
        assert_eq!(step(8, true, 2.0), Step::Cancel);
        assert_eq!(step(0, true, 2.0), Step::BackOff);
        assert_eq!(step(5, false, 10.0), Step::Cancel);
    }

    #[test]
    fn hand_switch_has_hysteresis_and_needs_arrows() {
        assert_eq!(choose_hand(Hand::Bow, Some(2.0), true, 10), Hand::Sword);
        assert_eq!(choose_hand(Hand::Sword, Some(4.0), true, 10), Hand::Sword);
        assert_eq!(choose_hand(Hand::Sword, Some(7.0), true, 10), Hand::Bow);
        assert_eq!(choose_hand(Hand::Bow, Some(9.0), true, 0), Hand::Sword);
        assert_eq!(choose_hand(Hand::Sword, None, false, 10), Hand::Sword);
    }
}
