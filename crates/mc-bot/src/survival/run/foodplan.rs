//! Food before risk (docs/SURVIVAL_RESEARCH.md, item 1): how much eating the bot carries, how much
//! it must carry before going underground, and when it eats or runs instead. Pure; thresholds
//! are starting values to tune in soaks.

use super::junk::RAW;
use crate::survival::plan::Inventory;
use std::collections::BTreeMap;

/// Where the next stretch of work happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Surface,
    Underground,
    Nether,
}

/// Hunger points carried below which the bot does not go (further) down.
pub const MIN_UNDERGROUND: u32 = 10;
/// Hunger points to stock before going underground (about five cooked beef).
pub const WANT_UNDERGROUND: u32 = 40;
pub const MIN_NETHER: u32 = 20;
pub const WANT_NETHER: u32 = 80;
/// Eat at or below this food level (also the old `junk` rule).
pub const EAT_AT: i32 = 14;
/// Eat when hurt below this health and the bar is not full.
pub const EAT_HURT_HEALTH: f32 = 14.0;
/// Burning with less health than this: eat (golden or not, the bar heals).
pub const EAT_BURNING_HEALTH: f32 = 6.0;
/// "Run, do not eat": health and food both below 3 with a threat near.
pub const DESPERATE: f32 = 3.0;
/// Armor points that can take hits during the 1.6 seconds of a meal.
pub const TANK_ARMOR: u32 = 15;

/// Hunger points an edible item restores; raw meat counts as cooked (it will be smelted).
pub fn points(item: &str) -> u32 {
    match item {
        "cooked_beef" | "cooked_porkchop" | "beef" | "porkchop" => 8,
        "cooked_mutton" | "cooked_salmon" | "cooked_chicken" | "mutton" | "chicken" | "salmon" | "golden_carrot" => 6,
        "cooked_rabbit" | "cooked_cod" | "rabbit" | "cod" | "bread" | "baked_potato" => 5,
        "apple" => 4,
        "carrot" => 3,
        _ => 0,
    }
}

/// All hunger points carried.
pub fn food_units(inv: &Inventory) -> u32 {
    inv.items.iter().map(|(n, c)| points(n) * c).sum()
}

/// Hunger points carried in food that is ready to eat: raw meat (counted as cooked by
/// [`points`]) is left out. The Nether gate counts this, after the raw meat is cooked.
pub fn cooked_units(inv: &Inventory) -> u32 {
    inv.items.iter().filter(|(n, _)| !RAW.contains(&n.as_str())).map(|(n, c)| points(n) * c).sum()
}

/// The raw meat carried, as the cooked item each becomes, with the count held (to cook first).
pub fn raw_meat_held(inv: &Inventory) -> Vec<(String, u32)> {
    RAW.iter().filter_map(|raw| inv.items.get(*raw).filter(|c| **c > 0).map(|c| (format!("cooked_{raw}"), *c))).collect()
}

/// `(min, want)` hunger points for a stage.
pub fn need(stage: Stage) -> (u32, u32) {
    match stage {
        Stage::Surface => (0, 0),
        Stage::Underground => (MIN_UNDERGROUND, WANT_UNDERGROUND),
        Stage::Nether => (MIN_NETHER, WANT_NETHER),
    }
}

/// May the bot go into (or stay in) `stage` with this food?
pub fn stocked(stage: Stage, inv: &Inventory) -> bool {
    food_units(inv) >= need(stage).0
}

/// Whether a wanted list means working underground (ores, iron and diamond things).
pub fn underground_bound(wanted: &BTreeMap<String, u32>) -> bool {
    wanted.keys().any(|k| {
        k.starts_with("iron_") || k.starts_with("diamond") || k.starts_with("golden_") || matches!(k.as_str(), "coal" | "shield" | "redstone" | "lapis_lazuli" | "bucket")
    })
}

/// Cooked items to hunt for so the stock reaches `want` (at most `cap`).
pub fn meals_missing(stage: Stage, inv: &Inventory, cap: u32) -> u32 {
    let (_, want) = need(stage);
    want.saturating_sub(food_units(inv)).div_ceil(8).min(cap)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meal {
    /// Eat now.
    Eat,
    /// Not hungry enough, or nothing to eat.
    No,
    /// A meal would be taken under attack: finish the fight or flee first.
    Later,
    /// Nearly dead and starving with a threat near: run, do not eat.
    Run,
}

/// The eat policy: hunger or injury makes eating wanted; a threat near turns it into `Later`
/// (or `Run` when both bars are below 3), unless armor can take the hits.
pub fn eat_policy(health: f32, food: i32, burning: bool, armor: u32, threat: bool, has_food: bool) -> Meal {
    if !has_food {
        return Meal::No;
    }
    let wanted = food <= EAT_AT || (health < EAT_HURT_HEALTH && food < 20) || (burning && health < EAT_BURNING_HEALTH);
    if !wanted {
        return Meal::No;
    }
    if threat && health < DESPERATE && (food as f32) < DESPERATE {
        return Meal::Run;
    }
    if threat && armor < TANK_ARMOR {
        return Meal::Later;
    }
    Meal::Eat
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv(items: &[(&str, u32)]) -> Inventory {
        let mut i = Inventory::default();
        for (n, c) in items {
            i.add(n, *c, None);
        }
        i
    }

    #[test]
    fn units_count_raw_as_cooked_and_ignore_the_rest() {
        assert_eq!(food_units(&inv(&[("cooked_beef", 3), ("beef", 1), ("bread", 2), ("cobblestone", 64), ("rotten_flesh", 4)])), 24 + 8 + 10);
        assert_eq!(food_units(&inv(&[])), 0);
    }

    #[test]
    fn cooked_units_leave_the_raw_meat_out() {
        assert_eq!(cooked_units(&inv(&[("beef", 4), ("porkchop", 2), ("chicken", 3)])), 0);
        assert_eq!(cooked_units(&inv(&[("cooked_beef", 2), ("beef", 4), ("bread", 1)])), 16 + 5);
        assert_eq!(food_units(&inv(&[("beef", 4)])), 32, "the other counts keep raw meat at cooked values");
    }

    #[test]
    fn the_stage_gate_has_a_floor_and_a_want() {
        assert_eq!(need(Stage::Underground), (10, 40));
        assert_eq!(need(Stage::Nether), (20, 80));
        assert!(stocked(Stage::Surface, &inv(&[])));
        assert!(!stocked(Stage::Underground, &inv(&[("bread", 1)])));
        assert!(stocked(Stage::Underground, &inv(&[("bread", 2)])));
        assert_eq!(meals_missing(Stage::Underground, &inv(&[]), 8), 5);
        assert_eq!(meals_missing(Stage::Underground, &inv(&[("cooked_beef", 5)]), 8), 0);
        assert_eq!(meals_missing(Stage::Nether, &inv(&[]), 8), 8);
    }

    #[test]
    fn deep_work_is_recognised_from_the_wanted_list() {
        let w = |n: &str| BTreeMap::from([(n.to_string(), 1)]);
        assert!(underground_bound(&w("iron_pickaxe")) && underground_bound(&w("diamond")) && underground_bound(&w("coal")));
        assert!(!underground_bound(&w("oak_log")) && !underground_bound(&w("stone_pickaxe")) && !underground_bound(&w("cooked_beef")));
    }

    #[test]
    fn eating_follows_hunger_injury_fire_and_threats() {
        let p = |h, f, burn, armor, threat| eat_policy(h, f, burn, armor, threat, true);
        assert_eq!(p(20.0, 20, false, 0, false), Meal::No);
        assert_eq!(p(20.0, 14, false, 0, false), Meal::Eat);
        assert_eq!(p(13.0, 19, false, 0, false), Meal::Eat);
        assert_eq!(p(13.0, 20, false, 0, false), Meal::No);
        assert_eq!(p(5.0, 20, true, 0, false), Meal::Eat);
        assert_eq!(p(10.0, 20, true, 0, false), Meal::No);
        assert_eq!(p(10.0, 10, false, 0, true), Meal::Later);
        assert_eq!(p(10.0, 10, false, 15, true), Meal::Eat);
        assert_eq!(p(2.0, 2, false, 20, true), Meal::Run);
        assert_eq!(p(2.0, 2, false, 0, false), Meal::Eat);
        assert_eq!(eat_policy(10.0, 5, false, 0, false, false), Meal::No);
    }
}
