//! The first gear, in order: a wooden pickaxe and sword, then stone ones, and a shield as soon as
//! one iron ingot is carried. Each stage holds the earlier ones, so a sword is never left for later.

use super::Inventory;
use std::collections::BTreeMap;

const TIERS: [&str; 5] = ["wooden", "stone", "iron", "diamond", "netherite"];

fn owns(have: &Inventory, item: &str) -> bool {
    have.items.get(item).is_some_and(|n| *n > 0) || have.tools.iter().any(|t| t.0 == item)
}

/// Whether a tool of `kind` at tier `from` or better is carried.
fn owns_from(have: &Inventory, kind: &str, from: usize) -> bool {
    TIERS[from..].iter().any(|t| owns(have, &format!("{t}_{kind}")))
}

/// One iron ingot and no shield yet.
pub fn wants_shield(have: &Inventory) -> bool {
    have.items.get("iron_ingot").is_some_and(|n| *n > 0) && !owns(have, "shield")
}

/// The stages of the wooden and stone tiers (and the shield), the ones in `range` of the two
/// tiers; each stage holds the tiers before it, so only the ones in `range` are returned.
fn tool_stages(have: &Inventory, range: std::ops::Range<usize>, shield: bool) -> Vec<BTreeMap<String, u32>> {
    let mut stages = Vec::new();
    let mut at = BTreeMap::new();
    for (tier, name) in TIERS.iter().take(2).enumerate() {
        let mut grew = false;
        for kind in ["pickaxe", "sword"] {
            if !owns_from(have, kind, tier) {
                at.insert(format!("{name}_{kind}"), 1);
                grew = true;
            }
        }
        if grew && range.contains(&tier) {
            stages.push(at.clone());
        }
    }
    if shield && wants_shield(have) {
        at.insert("shield".to_string(), 1);
        stages.push(at.clone());
    }
    stages
}

/// The wooden pickaxe only (owner's order: no wooden sword): the first stage of the early order.
pub fn wooden_stages(have: &Inventory) -> Vec<BTreeMap<String, u32>> {
    if owns_from(have, "pickaxe", 0) {
        return Vec::new();
    }
    vec![BTreeMap::from([("wooden_pickaxe".to_string(), 1)])]
}

/// Owner's order: the stone pickaxe and the stone sword in one step (the sword is for fights),
/// then the furnace as its own step. The shield is no longer here: it is the first iron piece.
/// Each stage holds the ones before.
pub fn after_bed_stages(have: &Inventory) -> Vec<BTreeMap<String, u32>> {
    let mut stages = Vec::new();
    let mut at: BTreeMap<String, u32> = BTreeMap::new();
    if !owns_from(have, "pickaxe", 1) {
        at.insert("stone_pickaxe".to_string(), 1);
    }
    if !owns_from(have, "sword", 1) {
        at.insert("stone_sword".to_string(), 1);
    }
    if !at.is_empty() {
        stages.push(at.clone());
    }
    if !owns(have, "furnace") {
        at.insert("furnace".to_string(), 1);
        stages.push(at);
    }
    stages
}

/// Wanted lists to run before anything else: only what is still missing is asked for.
pub fn early_stages(have: &Inventory) -> Vec<BTreeMap<String, u32>> {
    tool_stages(have, 0..2, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(s: &BTreeMap<String, u32>) -> Vec<&str> {
        s.keys().map(String::as_str).collect()
    }

    #[test]
    fn from_nothing_the_wooden_pair_comes_first_then_the_stone_pair() {
        let stages = early_stages(&Inventory::default());
        assert_eq!(stages.len(), 2);
        assert_eq!(keys(&stages[0]), ["wooden_pickaxe", "wooden_sword"]);
        assert_eq!(keys(&stages[1]), ["stone_pickaxe", "stone_sword", "wooden_pickaxe", "wooden_sword"]);
    }

    #[test]
    fn wooden_tools_come_before_the_bed_and_stone_after_it() {
        // owner's order: the wooden pickaxe alone, then the stone pair in one step, then the furnace
        let wooden = wooden_stages(&Inventory::default());
        assert_eq!(wooden.len(), 1);
        assert_eq!(keys(&wooden[0]), ["wooden_pickaxe"]);
        let after = after_bed_stages(&Inventory::default());
        assert_eq!(after.len(), 2, "the stone pair, then the furnace");
        assert_eq!(keys(&after[0]), ["stone_pickaxe", "stone_sword"]);
        assert_eq!(keys(&after[1]), ["furnace", "stone_pickaxe", "stone_sword"]);
        // the wooden pickaxe held: nothing left of the wooden stage
        let have = Inventory::parse("wooden_pickaxe 1
").unwrap();
        assert!(wooden_stages(&have).is_empty());
        assert_eq!(keys(&after_bed_stages(&have)[0]), ["stone_pickaxe", "stone_sword"]);
        assert_eq!(keys(&after_bed_stages(&have)[1]), ["furnace", "stone_pickaxe", "stone_sword"]);
    }

    #[test]
    fn three_black_wool_make_a_black_bed_from_the_wool() {
        let want = BTreeMap::from([("black_bed".to_string(), 1)]);
        let have = Inventory::parse("black_wool 3\noak_planks 3\n").unwrap();
        let p = super::super::plan(&want, &have);
        assert!(p.unobtainable.is_empty(), "{:?}", p.unobtainable);
        let made = p.tasks.iter().any(|t| {
            let s = format!("{:?}", t.action);
            s.contains("Craft { item: \"black_bed\"") && s.contains("(\"black_wool\", 3)")
        });
        assert!(made, "the black bed is crafted from the black wool: {:?}", p.tasks.iter().map(|t| format!("{:?}", t.action)).collect::<Vec<_>>());
        assert!(!p.tasks.iter().any(|t| format!("{:?}", t.action).contains("white_wool")), "no white wool is hunted");
    }

    #[test]
    fn cooked_meat_is_smelted_in_a_furnace_made_from_cobblestone() {
        let want = BTreeMap::from([("cooked_beef".to_string(), 4)]);
        let have = Inventory::parse("beef 4\ncobblestone 8\ncoal 1\nwooden_pickaxe 1\n").unwrap();
        let p = super::super::plan(&want, &have);
        assert!(p.unobtainable.is_empty(), "{:?}", p.unobtainable);
        let all: Vec<String> = p.tasks.iter().map(|t| format!("{:?}", t.action)).collect();
        assert!(all.iter().any(|s| s.starts_with("Craft { item: \"furnace\"") && s.contains("(\"cobblestone\", 8)")), "{all:?}");
        assert!(all.iter().any(|s| s.contains("Smelt") && s.contains("cooked_beef")), "{all:?}");
    }

    #[test]
    fn better_tools_held_skip_the_lower_stage() {
        let have = Inventory::parse("stone_pickaxe 1\n").unwrap();
        let stages = early_stages(&have);
        assert_eq!(stages.len(), 2);
        assert_eq!(keys(&stages[0]), ["wooden_sword"]);
        assert_eq!(keys(&stages[1]), ["stone_sword", "wooden_sword"]);
        let kit = Inventory::parse("iron_pickaxe 1\niron_sword 1\n").unwrap();
        assert!(early_stages(&kit).is_empty());
    }

    #[test]
    fn a_shield_is_asked_for_with_the_first_iron() {
        let have = Inventory::parse("iron_pickaxe 1\niron_sword 1\niron_ingot 1\n").unwrap();
        let stages = early_stages(&have);
        assert_eq!(stages.len(), 1);
        assert_eq!(keys(&stages[0]), ["shield"]);
        assert!(!wants_shield(&Inventory::parse("iron_ingot 1\nshield 1\n").unwrap()));
        assert!(!wants_shield(&Inventory::default()));
    }

    #[test]
    fn every_stage_is_obtainable_from_nothing() {
        for s in early_stages(&Inventory::default()) {
            let p = super::super::plan(&s, &Inventory::default());
            assert!(p.unobtainable.is_empty(), "{:?}", p.unobtainable);
        }
        let iron = BTreeMap::from([("shield".to_string(), 1)]);
        assert!(super::super::plan(&iron, &Inventory::parse("iron_ingot 1").unwrap()).unobtainable.is_empty());
    }
}
