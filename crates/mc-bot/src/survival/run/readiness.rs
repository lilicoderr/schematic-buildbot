//! Readiness gate (docs/SURVIVAL_RESEARCH.md, item 2): what the bot must wear and carry before
//! cave and diamond depth. Pure; `gates` applies it to a run.

use super::ctx::SCAFFOLD;
use super::foodplan::food_units;
use crate::survival::plan::Inventory;

/// Mining below this height counts as depth: the gate applies.
pub const DEPTH_Y: i32 = 0;
/// Armor points worn (iron helmet, chestplate and leggings make 13).
pub const MIN_ARMOR: u32 = 10;
pub const MIN_TORCHES: u32 = 16;
pub const MIN_BLOCKS: u32 = 64;
/// Hunger points carried before depth (half the want of `foodplan`).
pub const MIN_DEPTH_FOOD: u32 = 20;

/// Which gates are on. `Run::new` starts with none (tests and plain gathering); `survive_until`
/// turns them all on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gates {
    pub food: bool,
    pub readiness: bool,
}

impl Gates {
    pub const ON: Gates = Gates { food: true, readiness: true };
}

/// What is worn and carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kit {
    pub armor: u32,
    pub shield: bool,
    pub sword: bool,
    pub torches: u32,
    pub blocks: u32,
    pub food: u32,
}

fn iron_or_better_sword(name: &str) -> bool {
    ["iron_sword", "diamond_sword", "netherite_sword"].contains(&name)
}

pub fn kit_of(inv: &Inventory, armor: u32, shield: bool) -> Kit {
    let held = |n: &str| inv.items.get(n).copied().unwrap_or(0);
    Kit {
        armor,
        shield: shield || held("shield") > 0 || inv.tools.iter().any(|t| t.0 == "shield"),
        sword: inv.tools.iter().any(|t| iron_or_better_sword(&t.0)) || ["iron_sword", "diamond_sword"].iter().any(|s| held(s) > 0),
        torches: held("torch"),
        blocks: SCAFFOLD.iter().map(|s| held(s)).sum(),
        food: food_units(inv),
    }
}

/// What is still missing for depth, in the order to fix it.
pub fn missing(k: &Kit) -> Vec<&'static str> {
    let mut out = Vec::new();
    if k.armor < MIN_ARMOR {
        out.push("iron armor");
    }
    if !k.sword {
        out.push("sword");
    }
    if !k.shield {
        out.push("shield");
    }
    if k.torches < MIN_TORCHES {
        out.push("torches");
    }
    if k.blocks < MIN_BLOCKS {
        out.push("blocks");
    }
    if k.food < MIN_DEPTH_FOOD {
        out.push("food");
    }
    out
}

/// Does mining at `level` need the full kit?
pub fn is_depth(level: i32) -> bool {
    level < DEPTH_Y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Kit {
        Kit { armor: 13, shield: true, sword: true, torches: 16, blocks: 64, food: 40 }
    }

    #[test]
    fn a_full_kit_misses_nothing_and_each_gap_is_named() {
        assert!(missing(&full()).is_empty());
        assert_eq!(missing(&Kit { armor: 9, ..full() }), ["iron armor"]);
        assert_eq!(missing(&Kit { sword: false, shield: false, ..full() }), ["sword", "shield"]);
        assert_eq!(missing(&Kit { torches: 15, blocks: 63, food: 19, ..full() }), ["torches", "blocks", "food"]);
        assert_eq!(missing(&Kit { armor: 0, shield: false, sword: false, torches: 0, blocks: 0, food: 0 }).len(), 6);
    }

    #[test]
    fn the_kit_is_read_from_the_inventory() {
        let mut inv = Inventory::default();
        inv.add("iron_sword", 1, None);
        inv.add("shield", 1, None);
        inv.add("torch", 16, None);
        inv.add("cobblestone", 40, None);
        inv.add("dirt", 24, None);
        inv.add("cooked_beef", 3, None);
        let k = kit_of(&inv, 11, false);
        assert_eq!(k, Kit { armor: 11, shield: true, sword: true, torches: 16, blocks: 64, food: 24 });
        assert_eq!(missing(&k), Vec::<&str>::new());
        assert!(!kit_of(&Inventory::default(), 0, false).sword);
        let mut stone = Inventory::default();
        stone.add("stone_sword", 1, None);
        assert!(!kit_of(&stone, 0, false).sword, "stone is not enough");
    }

    #[test]
    fn only_below_the_depth_line_needs_the_kit() {
        assert!(is_depth(-1) && !is_depth(0) && !is_depth(16));
        assert_eq!(Gates::default(), Gates { food: false, readiness: false });
    }
}
