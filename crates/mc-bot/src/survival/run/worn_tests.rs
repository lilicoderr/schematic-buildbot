//! Worn armor and the off-hand shield count as owned when planning, and the bag alone is what
//! actions work on: a bot that has put its iron kit on must not go and mine the same iron again.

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

/// A bot with food and blocks in the bag, `worn` armor and off-hand worn, `bag` carried.
fn kitted(worn: &[&'static str], bag: &[&str]) -> Run<Mock> {
    let mut mock = Mock::new(flat);
    mock.inv.add("cobblestone", 64, None);
    mock.inv.add("cooked_beef", 64, None);
    for item in bag {
        mock.inv.add(item, 1, None);
    }
    mock.worn = worn.to_vec();
    Run::new(mock, State::default())
}

const KIT: [(&str, u32); 3] = [("iron_helmet", 1), ("iron_chestplate", 1), ("shield", 1)];

#[test]
fn worn_armor_and_shield_are_owned_so_the_kit_is_not_mined_again() {
    let r = kitted(&["iron_helmet", "iron_chestplate", "shield"], &[]);
    assert!(r.current_plan(&want(&KIT)).tasks.is_empty(), "worn kit planned again");
    assert!(!r.body.carried().items.contains_key("iron_helmet"), "carried() must stay the bag");
    let have = owned(&r.body);
    assert_eq!(have.items.get("iron_helmet"), Some(&1));
    assert_eq!(have.items.get("shield"), Some(&1));
}

#[test]
fn the_same_kit_in_the_bag_is_owned_too() {
    let r = kitted(&[], &["iron_helmet", "iron_chestplate", "shield"]);
    assert!(r.current_plan(&want(&KIT)).tasks.is_empty());
}

#[test]
fn a_bag_shield_is_counted_once_though_the_mock_has_shield_from_it() {
    let r = kitted(&[], &["shield"]);
    assert_eq!(owned(&r.body).items.get("shield"), Some(&1));
}

#[test]
fn a_piece_that_is_not_there_is_still_planned() {
    let r = kitted(&["iron_helmet"], &[]);
    assert!(!r.current_plan(&want(&KIT)).tasks.is_empty(), "the missing chestplate must be made");
}
