//! Choosing the weapon and armour from item names, and whether a sword swing is safe.

use crate::world::Vec3;

const TIERS: [&str; 6] = ["wooden", "golden", "stone", "iron", "diamond", "netherite"];

/// (damage, attacks per second) of a melee weapon, 1.21.1 values.
pub fn weapon_stats(name: &str) -> Option<(f32, f32)> {
    let (tier, kind) = name.split_once('_')?;
    let t = TIERS.iter().position(|x| *x == tier)?;
    match kind {
        "sword" => Some(([4.0, 4.0, 5.0, 6.0, 7.0, 8.0][t], 1.6)),
        "axe" => Some(([7.0, 7.0, 9.0, 9.0, 9.0, 10.0][t], [0.8, 1.0, 0.8, 0.9, 1.0, 1.0][t])),
        _ => None,
    }
}

/// The weapon with the most damage per second; axes only count when no sword may be swung.
pub fn best_weapon<'a>(names: &[&'a str], sword_allowed: bool) -> Option<&'a str> {
    names
        .iter()
        .copied()
        .filter(|n| sword_allowed || !n.ends_with("_sword"))
        .filter_map(|n| weapon_stats(n).map(|(d, s)| (n, d * s)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|w| w.0)
}

/// Ticks until a swing is fully charged again.
pub fn charge_ticks(weapon: Option<&str>) -> i32 {
    let speed = weapon.and_then(weapon_stats).map_or(4.0, |w| w.1);
    (20.0 / speed).ceil() as i32
}

/// (player inventory armour slot 5..=8, defence points).
pub fn armor_piece(name: &str) -> Option<(usize, u32)> {
    let (tier, kind) = name.rsplit_once('_')?;
    let slot = ["helmet", "chestplate", "leggings", "boots"].iter().position(|k| *k == kind)?;
    let points = match tier {
        "leather" => [1, 3, 2, 1],
        "golden" => [2, 5, 3, 1],
        "chainmail" => [2, 5, 4, 1],
        "iron" => [2, 6, 5, 2],
        "diamond" | "netherite" => [3, 8, 6, 3],
        _ => return None,
    };
    Some((5 + slot, points[slot]))
}

/// Toughness of one armour piece: diamond 2, netherite 3, the rest none.
pub fn armor_toughness(name: &str) -> f64 {
    match name.rsplit_once('_') {
        Some(("diamond", _)) => 2.0,
        Some(("netherite", _)) => 3.0,
        _ => 0.0,
    }
}

/// Total (defence points, toughness) of worn pieces named in slots 5..=8.
pub fn armor_stats<'a>(worn: impl IntoIterator<Item = &'a str>) -> (f64, f64) {
    worn.into_iter().filter_map(|n| armor_piece(n).map(|a| (f64::from(a.1), armor_toughness(n)))).fold((0.0, 0.0), |s, a| (s.0 + a.0, s.1 + a.1))
}

/// A sword sweep also damages whatever stands next to the target (docs/RE/combat.md). It is only
/// allowed when nothing that is not one of the four mobs, above all no player, is anywhere near.
pub fn sweep_safe(target: Vec3, bystanders: &[Vec3]) -> bool {
    bystanders.iter().all(|b| target.horiz_dist(*b) > 3.5 || (target.y - b.y).abs() > 3.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swords_win_unless_a_bystander_forbids_them() {
        let bag = ["stone_axe", "iron_sword", "stick"];
        assert_eq!(best_weapon(&bag, true), Some("iron_sword"));
        assert_eq!(best_weapon(&bag, false), Some("stone_axe"));
        assert_eq!(charge_ticks(Some("iron_sword")), 13);
        assert_eq!(armor_piece("iron_chestplate"), Some((6, 6)));
        assert_eq!(armor_piece("stick"), None);
    }

    #[test]
    fn known_kits_have_known_armor() {
        let kit = |t: &str| ["helmet", "chestplate", "leggings", "boots"].map(|k| format!("{t}_{k}"));
        let stats = |t: &str| armor_stats(kit(t).iter().map(String::as_str));
        assert_eq!(stats("iron"), (15.0, 0.0));
        assert_eq!(stats("diamond"), (20.0, 8.0));
        assert_eq!(stats("netherite"), (20.0, 12.0));
        assert_eq!(armor_stats(["stick", "diamond_helmet"]), (3.0, 2.0));
    }

    #[test]
    fn a_player_beside_the_target_forbids_the_sweep() {
        let target = Vec3::new(0.0, 64.0, 0.0);
        assert!(!sweep_safe(target, &[Vec3::new(1.5, 64.0, 1.0)]));
        assert!(sweep_safe(target, &[Vec3::new(8.0, 64.0, 0.0)]));
    }
}
