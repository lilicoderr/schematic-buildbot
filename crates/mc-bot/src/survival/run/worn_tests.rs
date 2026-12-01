//! Worn armor and the off-hand count as owned when planning, and the bag alone is what actions
//! work on: a bot that has put its iron kit on must not go and mine the same iron again.

use super::body::owned;
use super::mock::Mock;
use super::{Body, Run, State};
use crate::world::BlockPos;
use std::collections::BTreeMap;

fn flat(p: BlockPos) -> &'static str {
    if p.y >= 64 { "air" } else { "stone" }
}

fn want(items: &[(&str, u32)]) -> BTreeMap<String, u32> {
    items.iter().map(|(item, n)| (item.to_string(), *n)).collect()
}

/// A bot with its food and blocks in the bag and `kit` either worn or carried.
fn kitted(kit: &[&str], worn: bool) -> Run<Mock> {
    let mut mock = Mock::new(flat);
    mock.inv.add("cobblestone", 64, None);
    mock.inv.add("cooked_beef", 64, None);
    for item in kit {
        if worn {
            mock.worn.add(item, 1, None);
        } else {
            mock.inv.add(item, 1, None);
        }
    }
    Run::new(mock, State::default())
}

const IRON_KIT: [&str; 3] = ["iron_helmet", "iron_chestplate", "shield"];

#[test]
fn worn_armor_and_shield_are_owned_so_the_kit_is_not_mined_again() {
    let r = kitted(&IRON_KIT, true);
    let wanted = want(&[("iron_helmet", 1), ("iron_chestplate", 1), ("shield", 1)]);
    assert!(r.current_plan(&wanted).tasks.is_empty(), "worn kit planned again");
    assert!(!r.body.carried().items.contains_key("iron_helmet"), "carried() must stay the bag");
    assert_eq!(owned(&r.body).items.get("iron_helmet"), Some(&1));
}

#[test]
fn the_same_kit_in_the_bag_is_owned_too() {
    let r = kitted(&IRON_KIT, false);
    let wanted = want(&[("iron_helmet", 1), ("iron_chestplate", 1), ("shield", 1)]);
    assert!(r.current_plan(&wanted).tasks.is_empty());
}

#[test]
fn a_piece_that_is_not_there_is_still_planned() {
    let r = kitted(&["iron_helmet"], true);
    let wanted = want(&[("iron_helmet", 1), ("iron_chestplate", 1)]);
    assert!(!r.current_plan(&wanted).tasks.is_empty(), "the missing chestplate must be made");
}
