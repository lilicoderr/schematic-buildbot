//! Flying projectiles of every kind (arrows, fireballs, tridents, potions, snowballs): a
//! simplified flight model that says when each one reaches the bot, and in what order the
//! shield has to turn toward them. Pure; the tracker feeds it entity positions and velocities.

use super::dodge::RAISE_LEAD;
use crate::world::Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Arrow,
    Trident,
    Potion,
    Snowball,
    /// Ghast and blaze balls: no gravity. A shield stops them.
    Fireball,
}

impl Kind {
    /// Blocks per tick squared pulling down.
    fn gravity(self) -> f64 {
        match self {
            Kind::Arrow | Kind::Trident | Kind::Potion => 0.05,
            Kind::Snowball => 0.03,
            Kind::Fireball => 0.0,
        }
    }

    /// Fraction of the speed kept each tick.
    fn drag(self) -> f64 {
        match self {
            Kind::Fireball => 1.0,
            _ => 0.99,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Projectile {
    pub id: i32,
    pub kind: Kind,
    pub pos: Vec3,
    /// Blocks per tick.
    pub vel: Vec3,
}

/// Longest flight looked ahead, in ticks.
const LOOKAHEAD: i32 = 80;
/// Half-width of the player plus the projectile.
const REACH_XZ: f64 = 0.55;

/// Ticks until the projectile enters the bot's hit box (feet at `feet`), if it ever does.
pub fn arrival(p: &Projectile, feet: Vec3) -> Option<i32> {
    arrival_within(p, feet, REACH_XZ)
}

/// The same with a wider reach: a bot that walks meanwhile moves into the line of an arrow
/// that would pass beside it, so the shield is raised for those as well.
pub fn arrival_within(p: &Projectile, feet: Vec3, reach: f64) -> Option<i32> {
    let (mut pos, mut vel) = (p.pos, p.vel);
    for t in 1..=LOOKAHEAD {
        pos = Vec3::new(pos.x + vel.x, pos.y + vel.y, pos.z + vel.z);
        vel = Vec3::new(vel.x * p.kind.drag(), vel.y * p.kind.drag() - p.kind.gravity(), vel.z * p.kind.drag());
        let inside = (pos.x - feet.x).abs() < reach && (pos.z - feet.z).abs() < reach && pos.y > feet.y - 0.25 && pos.y < feet.y + 2.05;
        if inside {
            return Some(t);
        }
    }
    None
}

/// Where the projectile is after `ticks` more ticks of flight: just before it lands, this is
/// the side the shield has to face (an arrow that passes close by changes its bearing fast).
pub fn position_after(p: &Projectile, ticks: i32) -> Vec3 {
    let (mut pos, mut vel) = (p.pos, p.vel);
    for _ in 0..ticks.max(0) {
        pos = Vec3::new(pos.x + vel.x, pos.y + vel.y, pos.z + vel.z);
        vel = Vec3::new(vel.x * p.kind.drag(), vel.y * p.kind.drag() - p.kind.gravity(), vel.z * p.kind.drag());
    }
    pos
}

/// What the shield must do: face `from` and be up by `raise_at` ticks from now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cover {
    pub arrives: i32,
    pub raise_at: i32,
    pub from: Vec3,
}

/// Every projectile that will hit, soonest first: the order in which the shield turns.
pub fn cover_plan(projectiles: &[Projectile], feet: Vec3) -> Vec<Cover> {
    let mut plan: Vec<Cover> = projectiles
        .iter()
        .filter_map(|p| arrival(p, feet).map(|t| Cover { arrives: t, raise_at: (t - RAISE_LEAD).max(0), from: p.pos }))
        .collect();
    plan.sort_by_key(|c| c.arrives);
    plan
}

/// Whether one shield facing covers both sources: the shield stops what comes from the half
/// plane in front of it, so two sources less than 180 degrees apart share a facing.
pub fn share_a_facing(feet: Vec3, a: Vec3, b: Vec3) -> bool {
    let (ax, az, bx, bz) = (a.x - feet.x, a.z - feet.z, b.x - feet.x, b.z - feet.z);
    ax * bx + az * bz > -0.3 * ax.hypot(az) * bx.hypot(bz)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3::new(x, y, z)
    }

    #[test]
    fn an_arrow_flying_at_the_bot_arrives_and_one_flying_past_does_not() {
        let feet = at(0.5, 64.0, 0.5);
        // from 12 blocks east, level with the chest, a little lift for the drop
        let hit = Projectile { id: 1, kind: Kind::Arrow, pos: at(12.5, 65.4, 0.5), vel: at(-1.6, 0.04, 0.0) };
        let t = arrival(&hit, feet).expect("on target");
        assert!((6..=10).contains(&t), "{t}");
        let wide = Projectile { vel: at(-1.6, 0.04, 0.2), ..hit };
        assert_eq!(arrival(&wide, feet), None);
    }

    #[test]
    fn a_fireball_flies_straight() {
        let feet = at(0.5, 64.0, 0.5);
        let ball = Projectile { id: 2, kind: Kind::Fireball, pos: at(0.5, 65.0, 20.5), vel: at(0.0, 0.0, -1.0) };
        assert_eq!(arrival(&ball, feet), Some(20));
    }

    #[test]
    fn the_shield_turns_in_order_of_arrival() {
        let feet = at(0.5, 64.0, 0.5);
        let near = Projectile { id: 1, kind: Kind::Fireball, pos: at(0.5, 65.0, 8.5), vel: at(0.0, 0.0, -1.0) };
        let far = Projectile { id: 2, kind: Kind::Fireball, pos: at(-15.5, 65.0, 0.5), vel: at(1.0, 0.0, 0.0) };
        let plan = cover_plan(&[far, near], feet);
        assert_eq!(plan.len(), 2);
        assert!(plan[0].arrives < plan[1].arrives && plan[0].from.z > 8.0);
        assert_eq!(plan[0].raise_at, (plan[0].arrives - RAISE_LEAD).max(0));
        // south and west are 90 degrees apart: one facing covers both; opposite sides do not
        assert!(share_a_facing(feet, at(0.5, 64.0, 8.5), at(-15.5, 64.0, 0.5)));
        assert!(!share_a_facing(feet, at(0.5, 64.0, 8.5), at(0.5, 64.0, -8.5)));
    }
}
