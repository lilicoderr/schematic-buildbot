//! Which mob matters most, recomputed on every decision, and whether a fight can be won.

use super::mobs::{Hostile, MobKind, BOW_RANGE};
use crate::world::Vec3;

/// A creeper this close is "approaching".
const CREEPER_NEAR: f64 = 12.0;

/// Higher is more urgent. The tiers are 100 apart and closeness adds under 100, so: swelling
/// creeper, approaching creeper, aiming skeleton, spider, zombie, idle or far mobs.
pub fn priority(mob: &Hostile, feet: Vec3, sees_me: bool) -> f64 {
    let d = feet.dist(mob.pos);
    let tier = match mob.kind() {
        MobKind::Creeper if mob.swelling => 700.0,
        MobKind::Creeper if d < CREEPER_NEAR => 600.0,
        MobKind::Skeleton if mob.drawing && sees_me && d < BOW_RANGE + 2.0 => 500.0,
        MobKind::Spider if d < 10.0 => 400.0,
        MobKind::Zombie if d < 10.0 => 300.0,
        MobKind::Skeleton => 200.0,
        _ => 100.0,
    };
    tier + (99.0 - 4.0 * d).max(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Fight wherever convenient.
    Fight,
    /// Only from a good position.
    Careful,
    Flee,
}

/// Armour points from which the bot counts as armoured.
pub const ARMOURED: u32 = 8;

/// What the bot brings to a fight.
#[derive(Debug, Clone, Copy)]
pub struct Strength {
    /// Damage of the best melee weapon (1 for a bare hand).
    pub weapon_damage: f32,
    pub armor_points: u32,
    pub shield: bool,
    pub health: f32,
    pub food: i32,
}

pub fn estimate(me: Strength, mobs: &[Hostile], feet: Vec3) -> Verdict {
    let weight = |m: &Hostile| match m.kind() {
        MobKind::Zombie | MobKind::Spider => 1.0,
        MobKind::Skeleton => 1.4,
        MobKind::Creeper => 1.4,
    };
    let near: f64 = mobs.iter().filter(|m| feet.dist(m.pos) < 20.0).map(weight).sum();
    let weapon = f64::from(me.weapon_damage.max(1.0)) / 5.0;
    // a 6 damage hit through armour: the share that gets through
    let a = f64::from(me.armor_points.min(20));
    let taken = 1.0 - (a / 5.0).max(a - 3.0) / 25.0;
    let shield = if me.shield { 1.5 } else { 1.0 };
    let body = f64::from(me.health) / 20.0 * if me.food <= 6 { 0.8 } else { 1.0 };
    let capacity = 2.6 * weapon * body * shield / taken.max(0.35);
    // without real armour one hard arrow takes 7.5: leave earlier
    let low = if me.armor_points < ARMOURED { 8.0 } else { 6.0 };
    if me.health <= low || near > capacity * 2.2 {
        Verdict::Flee
    } else if near > capacity * 0.6 {
        Verdict::Careful
    } else {
        Verdict::Fight
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: i32, type_id: i32, d: f64) -> Hostile {
        Hostile::new(id, type_id, Vec3::new(d, 0.0, 0.0)).unwrap()
    }

    #[test]
    fn the_order_is_swelling_approaching_aiming_spider_zombie() {
        let me = Vec3::new(0.0, 0.0, 0.0);
        let mut swelling = at(1, 23, 6.0);
        swelling.swelling = true;
        let mut aiming = at(3, 91, 2.0);
        aiming.drawing = true;
        let order = [swelling, at(2, 23, 9.0), aiming, at(4, 100, 1.5), at(5, 124, 1.0)];
        let p: Vec<f64> = order.iter().map(|m| priority(m, me, true)).collect();
        assert!(p.windows(2).all(|w| w[0] > w[1]), "{p:?}");
    }

    #[test]
    fn gear_health_and_numbers_decide_the_verdict() {
        let me = Vec3::new(0.0, 0.0, 0.0);
        let horde: Vec<Hostile> = (0..5).map(|i| at(i, 124, 8.0)).collect();
        let stone = Strength { weapon_damage: 5.0, armor_points: 0, shield: true, health: 20.0, food: 20 };
        let iron = Strength { weapon_damage: 6.0, armor_points: 15, ..stone };
        assert_eq!(estimate(iron, &horde[..1], me), Verdict::Fight);
        assert_eq!(estimate(stone, &horde, me), Verdict::Careful);
        assert_eq!(estimate(Strength { health: 5.0, ..iron }, &horde[..1], me), Verdict::Flee);
        let bare = Strength { weapon_damage: 1.0, shield: false, ..stone };
        assert_eq!(estimate(bare, &horde, me), Verdict::Flee);
    }
}
