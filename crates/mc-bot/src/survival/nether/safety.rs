//! Rules for travelling and gathering in the Nether that depend on the mobs around (pure; the
//! executors ask them). Entity ids are the 1.21.1 registry's, as in combat/mobdata.rs.

use super::policy::piglins_calm;

pub const GHAST: i32 = 45;
pub const PIGLIN: i32 = 78;
pub const PIGLIN_BRUTE: i32 = 79;
pub const WITHER_SKELETON: i32 = 120;

/// Piglins this close see what the bot does to gold and chests.
pub const PIGLIN_SIGHT: f64 = 16.0;
/// A wither skeleton this close is a danger on a one block wide bridge: there is no room to
/// fight or flee, and its hits wither.
pub const WITHER_NEAR: f64 = 16.0;

/// Blocks that anger piglins when broken (even with gold armor on).
fn is_gold_block(name: &str) -> bool {
    matches!(
        name,
        "gold_block"
            | "raw_gold_block"
            | "nether_gold_ore"
            | "gilded_blackstone"
            | "gold_ore"
            | "deepslate_gold_ore"
    )
}

/// Containers that anger piglins when opened (and are never emptied by the gatherers anyway).
fn is_container(name: &str) -> bool {
    matches!(name, "chest" | "trapped_chest" | "barrel" | "ender_chest")
        || name.ends_with("shulker_box")
}

fn piglins(mobs: &[(i32, f64)]) -> bool {
    mobs.iter()
        .any(|&(t, d)| matches!(t, PIGLIN | PIGLIN_BRUTE) && d < PIGLIN_SIGHT)
}

/// Why the block `name` must be left alone while `mobs` (type id, distance) are about, or None.
/// Piglins stay calm for a player in gold armor, but never for mining gold or opening chests in
/// their sight; brutes ignore the armor altogether.
pub fn piglin_forbids(name: &str, mobs: &[(i32, f64)], worn: &[&str]) -> Option<&'static str> {
    if !piglins(mobs) {
        return None;
    }
    if is_gold_block(name) || is_container(name) {
        return Some("piglins are watching: no gold blocks or chests near them");
    }
    let brute = mobs
        .iter()
        .any(|&(t, d)| t == PIGLIN_BRUTE && d < PIGLIN_SIGHT);
    if !piglins_calm(worn) || brute {
        return Some("piglins are near and will not stay calm: not gathering here");
    }
    None
}

/// Why a bridge must not be started now, or None: a wither skeleton close by.
pub fn bridge_forbidden(mobs: &[(i32, f64)]) -> Option<&'static str> {
    mobs.iter()
        .any(|&(t, d)| t == WITHER_SKELETON && d < WITHER_NEAR)
        .then_some("a wither skeleton is near: not on a narrow bridge")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLD: &[&str] = &["golden_boots"];

    #[test]
    fn nothing_is_forbidden_without_piglins() {
        assert_eq!(
            piglin_forbids("gold_block", &[(GHAST, 5.0), (PIGLIN, 40.0)], &[]),
            None
        );
    }

    #[test]
    fn gold_and_chests_stay_untouched_in_sight_of_piglins_even_with_gold_armor() {
        let near = [(PIGLIN, 8.0)];
        for b in [
            "gold_block",
            "gilded_blackstone",
            "nether_gold_ore",
            "chest",
            "barrel",
            "trapped_chest",
        ] {
            assert!(piglin_forbids(b, &near, GOLD).is_some(), "{b}");
        }
        assert_eq!(piglin_forbids("netherrack", &near, GOLD), None);
    }

    #[test]
    fn without_gold_armor_or_near_a_brute_nothing_is_gathered() {
        assert!(piglin_forbids("netherrack", &[(PIGLIN, 8.0)], &["iron_helmet"]).is_some());
        assert!(piglin_forbids("netherrack", &[(PIGLIN_BRUTE, 8.0)], GOLD).is_some());
    }

    #[test]
    fn a_wither_skeleton_close_by_stops_a_bridge() {
        assert!(bridge_forbidden(&[(WITHER_SKELETON, 10.0)]).is_some());
        assert_eq!(
            bridge_forbidden(&[(WITHER_SKELETON, 30.0), (GHAST, 5.0)]),
            None
        );
    }
}
