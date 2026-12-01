//! The pure rules as the loop uses them, on the synthetic world.

use super::mock::Mock;
use super::{Body, Run, State};
use crate::survival::plan::Action;
use crate::world::BlockPos;
use std::collections::{BTreeMap, BTreeSet};

fn flat(p: BlockPos) -> &'static str {
    match p.y {
        y if y >= 64 => "air",
        _ => "stone",
    }
}

/// A roof of stone five blocks up: the bot below is in a tunnel.
fn cave(p: BlockPos) -> &'static str {
    if p.y == 68 { "stone" } else { flat(p) }
}

fn veins(p: BlockPos) -> &'static str {
    let ore = [(3, 63, 0), (4, 63, 0), (5, 63, 1), (1, 63, 3)];
    if ore.contains(&(p.x, p.y, p.z)) { "iron_ore" } else { flat(p) }
}

fn run(mock: Mock) -> Run<Mock> {
    Run::new(mock, State::default())
}

#[test]
fn junk_is_thrown_away_before_any_chest_is_built() {
    let mut mock = Mock::new(flat);
    mock.inv.add("cobblestone", 200, None);
    mock.inv.add("dirt", 10, None);
    mock.inv.add("rotten_flesh", 4, None);
    let mut r = run(mock);
    assert!(r.make_room(&BTreeSet::new()).is_ok());
    assert_eq!(r.body.count("cobblestone"), 64);
    // owner's rule: rotten flesh is food and is kept
    assert_eq!((r.body.count("dirt"), r.body.count("rotten_flesh")), (0, 4));
    assert!(r.state.chests.is_empty());
}

#[test]
fn what_the_plan_needs_is_not_thrown_away() {
    let mut mock = Mock::new(flat);
    mock.inv.add("cobblestone", 200, None);
    let mut r = run(mock);
    assert!(!r.toss_junk(&BTreeSet::from(["cobblestone".to_string()])).unwrap());
    assert_eq!(r.body.count("cobblestone"), 200);
}

#[test]
fn torches_go_up_in_tunnels_only() {
    let mut r = run(Mock::new(cave));
    r.body.inv.add("torch", 3, None);
    for _ in 0..8 {
        r.lit_tunnel();
    }
    assert_eq!(r.body.count("torch"), 2, "one torch after eight blocks");
    assert_eq!(r.state.placed.len(), 1, "and it is on record as the bot's own");
    let mut open = run(Mock::new(flat));
    open.body.inv.add("torch", 3, None);
    for _ in 0..20 {
        open.lit_tunnel();
    }
    assert_eq!(open.body.count("torch"), 3, "no torches under the open sky");
}

#[test]
fn a_weak_pickaxe_does_not_chase_ores_it_cannot_harvest() {
    let mut r = run(Mock::new(flat));
    assert!(r.harvestable(&["iron_ore"]).is_err(), "bare hands");
    r.body.inv.add("wooden_pickaxe", 1, None);
    assert!(r.harvestable(&["iron_ore"]).is_err());
    assert_eq!(r.harvestable(&["coal_ore", "iron_ore"]).unwrap(), ["coal_ore"]);
    assert_eq!(r.harvestable(&["stone"]).unwrap(), ["stone"], "plain blocks are not judged");
    r.body.inv.add("stone_pickaxe", 1, None);
    assert_eq!(r.harvestable(&["coal_ore", "iron_ore"]).unwrap(), ["iron_ore", "coal_ore"]);
}

#[test]
fn a_dug_ore_makes_its_vein_the_next_target() {
    let mut r = run(Mock::new(veins));
    let p = |x, y, z| BlockPos::new(x, y, z);
    r.follow_vein(p(3, 63, 0));
    assert_eq!(r.vein, [p(4, 63, 0), p(5, 63, 1)]);
    // the lone ore is nearer to the bot, but the vein goes first
    assert_eq!(r.prefer_vein(vec![p(1, 63, 3), p(5, 63, 1)]), [p(5, 63, 1)]);
    // once the vein is gone the others count again
    r.vein.clear();
    assert_eq!(r.prefer_vein(vec![p(1, 63, 3)]), [p(1, 63, 3)]);
}

#[test]
fn raw_meat_in_the_bag_is_planned_into_cooked_meat() {
    let mut mock = Mock::new(flat);
    mock.inv.add("beef", 3, None);
    let r = run(mock);
    assert_eq!(r.food_wants(), Some(("cooked_beef".to_string(), 3)));
    let plan = r.current_plan(&BTreeMap::new());
    assert!(plan.tasks.iter().any(|t| matches!(&t.action, Action::Smelt { .. })), "{plan:?}");
}
