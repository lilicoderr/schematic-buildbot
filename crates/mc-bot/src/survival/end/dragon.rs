//! The dragon itself: which phase it is in (read from its motion), the head hit box and how to
//! damage it: the sword on the head while it perches, the bow in flight.

use super::{endermen, EndAct, DragonSeen, Obs};
use crate::survival::combat::ranged::{arrow_speed, path_clear, solve, FULL_DRAW};
use crate::survival::combat::sight::{clear, eye, REACH};
use crate::world::Vec3;

/// The fountain (exit portal) stands at the world origin.
pub const FOUNTAIN: (f64, f64) = (0.5, 0.5);
/// Only the head takes full damage; every other part takes a quarter.
/// Non-head parts take `d / 4 + min(1, d)` ([`part_damage`]); about a quarter.
pub const BODY_FACTOR: f64 = 0.25;
/// Ticks after a hit during which further hits on the same part do nothing (10, as for mobs).
pub const IMMUNE_TICKS: i32 = 10;
/// Farthest bow shot at the dragon.
const SHOT_RANGE: f64 = 45.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Circling or strafing: the bow's phase.
    Flying,
    /// Coming down onto the fountain.
    Landing,
    /// Sitting on the fountain: breath, scanning, attacking; the sword's phase.
    Perched,
    /// Rushing at the player: get out of the way, shield.
    Charging,
}

/// Read the phase off the motion: a still dragon over the fountain sits, a descending one near
/// it lands, a fast one heading at us charges.
pub fn phase(d: &DragonSeen, feet: Vec3) -> Phase {
    let speed = (d.vel.x.powi(2) + d.vel.y.powi(2) + d.vel.z.powi(2)).sqrt();
    let over = d.pos.horiz_dist(Vec3::new(FOUNTAIN.0, d.pos.y, FOUNTAIN.1));
    if over < 8.0 && speed < 0.08 && d.pos.y < 75.0 {
        return Phase::Perched;
    }
    if over < 45.0 && d.vel.y < -0.1 && d.pos.y < 100.0 {
        return Phase::Landing;
    }
    let to_me = Vec3::new(feet.x - d.pos.x, 0.0, feet.z - d.pos.z);
    let n = to_me.x.hypot(to_me.z).max(0.01);
    let closing = (d.vel.x * to_me.x + d.vel.z * to_me.z) / n;
    if speed > 1.2 && closing > 0.9 * speed && n < 30.0 {
        return Phase::Charging;
    }
    Phase::Flying
}


impl Phase {
    /// EnderDragonPhase ids (wiki, "DragonPhase" NBT): 0 circling, 1 strafing, 2 landing approach,
    /// 3 landing, 4 take-off, 5 breath, 6 scanning, 7 roar before breath, 8 charging, 9 dying,
    /// 10 hovering. The dragon takes arrows only in flight and the sword only when it sits.
    pub fn from_server(id: i32) -> Phase {
        match id {
            2 | 3 => Phase::Landing,
            5..=7 => Phase::Perched,
            8 => Phase::Charging,
            _ => Phase::Flying,
        }
    }
}

/// Damage a part takes: the head all of it, every other part `d / 4 + min(1, d)` (wiki).
pub fn part_damage(d: f64, head: bool) -> f64 {
    if head {
        d
    } else {
        d / 4.0 + d.min(1.0)
    }
}

/// The server's phase when it sent one, else the motion heuristic.
pub fn phase_of(o: &Obs, d: &DragonSeen) -> Phase {
    o.phase.unwrap_or_else(|| phase(d, o.feet))
}
/// A sword swing at the head is a critical hit: falling, not on the ground, not sprinting.
pub fn critical(vel_y: f64, on_ground: bool) -> bool {
    vel_y < -0.05 && !on_ground
}

/// Where to stand to reach the head: beside it, outside the breath, on solid ground away from
/// the void; the nearest such spot to the bot.
pub fn striking_spot(o: &Obs, d: &DragonSeen) -> Vec3 {
    let mut best: Option<(f64, Vec3)> = None;
    for k in 0..16 {
        let a = f64::from(k) * std::f64::consts::TAU / 16.0;
        let p = Vec3::new(d.head.x + a.cos() * 2.3, o.feet.y, d.head.z + a.sin() * 2.3);
        if super::breath::in_cloud(p, o.clouds) || !super::void::safe_stand(o.grid, p, super::void::EDGE_MARGIN) {
            continue;
        }
        let dist = o.feet.dist(p);
        if best.is_none_or(|(b, _)| dist < b) {
            best = Some((dist, p));
        }
    }
    best.map_or(o.feet, |(_, p)| p)
}

/// Sword on a perched dragon: walk up, then swing at the head once in reach and sight.
pub fn strike(o: &Obs, d: &DragonSeen, charged: bool) -> EndAct {
    let e = eye(o.feet);
    if e.dist(d.head) <= REACH && clear(o.grid, e, d.head) {
        if !charged {
            return EndAct::Hold { face: d.head };
        }
        // the dragon is immune to critical hits in Java (its parts are not living entities): no jumping
        return EndAct::Strike { aim: d.head, critical: false };
    }
    EndAct::Walk { to: striking_spot(o, d) }
}

/// Bow on the dragon's head in flight, leading its motion.
pub fn shoot_flying(o: &Obs, d: &DragonSeen) -> EndAct {
    let e = eye(o.feet);
    let d_head = o.feet.dist(d.head);
    if o.arrows <= 0 || !o.has_bow || d_head > SHOT_RANGE || d_head < 6.0 {
        return EndAct::Idle;
    }
    let Some(speed) = arrow_speed(FULL_DRAW) else { return EndAct::Idle };
    let Some(a) = solve(e, d.head, d.vel, speed) else { return EndAct::Idle };
    if !path_clear(o.grid, e, &a, speed) {
        return EndAct::Idle;
    }
    if endermen::any_stare(o.grid, o.feet, a.yaw, a.pitch, o.enders, o.helmet) {
        return EndAct::Hold { face: Vec3::new(o.feet.x, o.feet.y - 1.0, o.feet.z) };
    }
    EndAct::Shoot { yaw: a.yaw, pitch: a.pitch, release: o.drawn >= FULL_DRAW }
}
