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

/// Wanted lists to run before anything else: only what is still missing is asked for.
pub fn early_stages(have: &Inventory) -> Vec<BTreeMap<String, u32>> {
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
        if grew {
            stages.push(at.clone());
        }
    }
    if wants_shield(have) {
        at.insert("shield".to_string(), 1);
        stages.push(at.clone());
    }
    stages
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
