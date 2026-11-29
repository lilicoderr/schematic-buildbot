//! Which carried armor and weapon to put on after a death or a restock. Pure.

use crate::survival::plan::Inventory;

pub const SLOTS: [&str; 4] = ["helmet", "chestplate", "leggings", "boots"];
const MATERIALS: [&str; 6] = ["leather", "golden", "chainmail", "iron", "diamond", "netherite"];

/// Armor points by material (helmet, chestplate, leggings, boots), 1.21.
fn points(material: &str, slot: &str) -> u32 {
    let row: [u32; 4] = match material {
        "leather" => [1, 3, 2, 1],
        "golden" => [2, 5, 3, 1],
        "chainmail" => [2, 5, 4, 1],
        "iron" => [2, 6, 5, 2],
        "diamond" => [3, 8, 6, 3],
        "netherite" => [3, 8, 6, 3],
        _ => [0; 4],
    };
    SLOTS.iter().position(|s| *s == slot).map_or(0, |i| row[i])
}

/// Armor points of worn pieces (item names like `iron_helmet`).
pub fn worn_points(worn: &[&str]) -> u32 {
    worn.iter().map(|w| {
        let (m, slot) = w.split_once('_').unwrap_or(("", ""));
        points(m, slot)
    }).sum()
}

/// The best piece for each slot that the inventory holds, best material by points, ties by
/// the order of [`MATERIALS`] (so netherite beats diamond). Armor items are in `items`.
pub fn armor_to_wear(inv: &Inventory) -> Vec<String> {
    let mut out = Vec::new();
    for slot in SLOTS {
        let best = MATERIALS.iter().enumerate()
            .filter(|(_, m)| inv.items.get(&format!("{m}_{slot}")).is_some_and(|n| *n > 0))
            .max_by_key(|(i, m)| (points(m, slot), *i));
        if let Some((_, m)) = best {
            out.push(format!("{m}_{slot}"));
        }
    }
    out
}

/// The sword to hold: the best tier carried.
pub fn best_sword(inv: &Inventory) -> Option<String> {
    const ORDER: [&str; 6] = ["wooden", "golden", "stone", "iron", "diamond", "netherite"];
    ORDER.iter().rev().map(|m| format!("{m}_sword")).find(|s| inv.items.get(s).is_some_and(|n| *n > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_piece_per_slot_is_chosen() {
        let mut inv = Inventory::default();
        for (i, n) in [("leather_helmet", 1), ("iron_helmet", 1), ("diamond_chestplate", 1), ("iron_chestplate", 1), ("golden_boots", 1)] {
            inv.add(i, n, None);
        }
        assert_eq!(armor_to_wear(&inv), ["iron_helmet", "diamond_chestplate", "golden_boots"]);
    }

    #[test]
    fn netherite_wins_ties_and_nothing_gives_nothing() {
        let mut inv = Inventory::default();
        inv.add("diamond_boots", 1, None);
        inv.add("netherite_boots", 1, None);
        assert_eq!(armor_to_wear(&inv), ["netherite_boots"]);
        assert!(armor_to_wear(&Inventory::default()).is_empty());
    }

    #[test]
    fn worn_armor_adds_up() {
        assert_eq!(worn_points(&["iron_helmet", "diamond_boots", "elytra"]), 5);
    }

    #[test]
    fn the_best_sword() {
        let mut inv = Inventory::default();
        assert_eq!(best_sword(&inv), None);
        inv.add("stone_sword", 1, None);
        inv.add("iron_sword", 1, None);
        assert_eq!(best_sword(&inv).as_deref(), Some("iron_sword"));
    }
}
