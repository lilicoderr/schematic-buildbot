//! Which diamond gear to make from the diamonds at hand: the pickaxe first (it opens the
//! rest of the ore), then the sword, then armor, chest first.

use super::tools::tool_of;
use super::Inventory;
use std::collections::BTreeMap;

const ORDER: [(&str, u32); 6] = [
    ("diamond_pickaxe", 3),
    ("diamond_sword", 2),
    ("diamond_chestplate", 8),
    ("diamond_leggings", 7),
    ("diamond_helmet", 5),
    ("diamond_boots", 4),
];

fn owns(have: &Inventory, item: &str) -> bool {
    have.items.get(item).is_some_and(|n| *n > 0) || (tool_of(item).is_some() && have.tools.iter().any(|t| t.0 == item))
}

/// What to make with `diamonds`, in order; nothing under three diamonds.
pub fn diamond_upgrades(mut diamonds: u32, have: &Inventory) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (item, cost) in ORDER {
        if diamonds >= cost && !owns(have, item) {
            diamonds -= cost;
            out.push(item);
        }
    }
    // a pickaxe that is not affordable blocks nothing else, but a sword before it would
    // spend the diamonds the pickaxe needs
    if !out.contains(&"diamond_pickaxe") && !owns(have, "diamond_pickaxe") {
        out.clear();
    }
    out
}

pub fn upgrade_wanted(diamonds: u32, have: &Inventory) -> BTreeMap<String, u32> {
    diamond_upgrades(diamonds, have).into_iter().map(|i| (i.to_string(), 1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickaxe_first_then_sword_then_armor() {
        let none = Inventory::default();
        assert!(diamond_upgrades(2, &none).is_empty());
        assert_eq!(diamond_upgrades(3, &none), ["diamond_pickaxe"]);
        assert_eq!(diamond_upgrades(5, &none), ["diamond_pickaxe", "diamond_sword"]);
        assert_eq!(diamond_upgrades(10, &none), ["diamond_pickaxe", "diamond_sword", "diamond_helmet"]);
        let kit = diamond_upgrades(24, &none);
        assert_eq!(&kit[..3], ["diamond_pickaxe", "diamond_sword", "diamond_chestplate"]);
    }

    #[test]
    fn owned_gear_is_skipped_and_the_pickaxe_gates_the_rest() {
        let have = Inventory::parse("diamond_pickaxe 1").unwrap();
        assert_eq!(diamond_upgrades(2, &have), ["diamond_sword"]);
        assert_eq!(upgrade_wanted(2, &have).len(), 1);
    }
}
