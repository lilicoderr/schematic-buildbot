//! Things the bot should still hold when a goal is done: food, building blocks, torches and
//! (with a bow) arrows. The reserve is added to the wanted list, so the plan makes what is
//! missing and keeps what is held.

use super::Inventory;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reserve {
    pub food: u32,
    pub blocks: u32,
    pub torches: u32,
    pub arrows: u32,
}

impl Default for Reserve {
    fn default() -> Self {
        Reserve { food: 12, blocks: 64, torches: 16, arrows: 16 }
    }
}

const OTHER_FOOD: [&str; 8] =
    ["cooked_porkchop", "cooked_mutton", "cooked_chicken", "cooked_rabbit", "cooked_cod", "cooked_salmon", "bread", "baked_potato"];
/// Raw meat and fruit: food the bot carries before it is cooked.
const RAW_FOOD: [&str; 9] = ["beef", "porkchop", "mutton", "chicken", "rabbit", "cod", "salmon", "apple", "cooked_beef"];

/// `wanted` plus the reserve. Arrows only count when a bow is held or wanted.
pub fn with_reserve(wanted: &BTreeMap<String, u32>, have: &Inventory, r: Reserve) -> BTreeMap<String, u32> {
    let mut out = wanted.clone();
    let bow = wanted.contains_key("bow") || have.tools.iter().any(|t| t.0 == "bow") || have.items.contains_key("bow");
    // owner's rule: food is gathered only when food < 14 or none is carried. So the food reserve
    // asks for beef only when no food at all is held (raw meat and fruit count as food too: live
    // R25 hunted porkchop at food 16-20 with two raw porkchop carried)
    let carries_food = have.items.iter().any(|(i, n)| *n > 0 && (OTHER_FOOD.contains(&i.as_str()) || RAW_FOOD.contains(&i.as_str())));
    let food = if carries_food { 0 } else { r.food };
    let list = [("cooked_beef", food), ("cobblestone", r.blocks), ("torch", r.torches), ("arrow", if bow { r.arrows } else { 0 })];
    if super::early::wants_shield(have) {
        out.entry("shield".to_string()).or_insert(1);
    }
    for (item, n) in list.into_iter().filter(|l| l.1 > 0) {
        let slot = out.entry(item.to_string()).or_default();
        // arrows are a stock, not an extra: a wanted 64 already holds the reserve's 16
        *slot = if item == "arrow" { (*slot).max(n) } else { *slot + n };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::replay::replay;
    use super::super::{plan_with, Options};
    use super::*;

    fn goal(item: &str, n: u32) -> BTreeMap<String, u32> {
        BTreeMap::from([(item.to_string(), n)])
    }

    #[test]
    fn the_first_iron_ingot_asks_for_a_shield() {
        let none = with_reserve(&goal("iron_pickaxe", 1), &Inventory::default(), Reserve::default());
        assert!(!none.contains_key("shield"));
        let iron = with_reserve(&goal("iron_pickaxe", 1), &Inventory::parse("iron_ingot 1").unwrap(), Reserve::default());
        assert_eq!(iron["shield"], 1);
    }

    #[test]
    fn arrows_need_a_bow() {
        let none = with_reserve(&goal("iron_pickaxe", 1), &Inventory::default(), Reserve::default());
        assert!(!none.contains_key("arrow") && none["torch"] == 16 && none["cobblestone"] == 64 && none["cooked_beef"] == 12);
        let bow = with_reserve(&goal("iron_pickaxe", 1), &Inventory::parse("bow 1").unwrap(), Reserve::default());
        assert_eq!(bow["arrow"], 16);
    }

    #[test]
    fn the_plan_ends_with_the_reserve_in_the_inventory() {
        let have = Inventory::parse("torch 16\ncobblestone 64").unwrap();
        let wanted = with_reserve(&goal("stone_pickaxe", 1), &have, Reserve { food: 0, ..Reserve::default() });
        let p = plan_with(&wanted, &have, Options::default());
        let w = replay(&p, &have).unwrap();
        assert!(w.count("torch") >= 16 && w.count("cobblestone") >= 64 && w.count("stone_pickaxe") >= 1);
        // the reserve was already held: no torch is crafted, and the pickaxe stones are extra
        assert!(!p.tasks.iter().any(|t| t.action.output().0 == "torch"));
    }

    /// Live R25: at food 16-20 the plan still hunted porkchop, because the food reserve asked for
    /// beef whatever the bot carried. Food is gathered only when none is carried (or hungry, in the run).
    #[test]
    fn the_food_reserve_asks_for_beef_only_when_no_food_is_carried() {
        let raw = Inventory::parse("porkchop 2").unwrap();
        assert!(!with_reserve(&goal("iron_pickaxe", 1), &raw, Reserve::default()).contains_key("cooked_beef"));
        let bread = Inventory::parse("bread 1").unwrap();
        assert!(!with_reserve(&goal("iron_pickaxe", 1), &bread, Reserve::default()).contains_key("cooked_beef"));
        let none = Inventory::parse("torch 1").unwrap();
        assert_eq!(with_reserve(&goal("iron_pickaxe", 1), &none, Reserve::default())["cooked_beef"], 12);
    }
}
