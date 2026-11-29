//! Food stock and readiness gates on the mock world: nothing goes underground hungry or unready,
//! a vulnerable bot at depth shelters, stocking up is hunting first.

use super::body::Fail;
use super::explore::Explorer;
use super::mock::{Mock, MockAnimal};
use super::readiness::Gates;
use super::{Run, State};
use crate::world::BlockPos;
use std::collections::BTreeMap;

fn flat(p: BlockPos) -> &'static str {
    if p.y >= 64 { "air" } else { "stone" }
}

/// A one-wide shaft of two cells (60, 61) under rock that reaches up to y 63.
fn cave(p: BlockPos) -> &'static str {
    if p.y >= 64 || (p.x == 0 && p.z == 0 && (60..=61).contains(&p.y)) { "air" } else { "stone" }
}

fn gated(mock: Mock) -> Run<Mock> {
    let mut r = Run::new(mock, State::default());
    r.gates = Gates::ON;
    r
}

fn why(r: &mut Run<Mock>, level: i32) -> Option<String> {
    match r.explore_underground(&mut Explorer::default(), level) {
        Err(Fail::Soft(s)) => Some(s),
        _ => None,
    }
}

fn kit(m: &mut Mock) {
    for (item, n) in [("iron_sword", 1), ("shield", 1), ("torch", 16), ("cobblestone", 64), ("cooked_beef", 5), ("stone_pickaxe", 1)] {
        m.inv.add(item, n, None);
    }
    m.armor = 13;
}

#[test]
fn a_hungry_bot_stays_on_the_surface_and_digs_nothing() {
    let mut mock = Mock::new(flat);
    mock.inv.add("stone_pickaxe", 1, None);
    mock.inv.add("bread", 1, None);
    let mut r = gated(mock);
    assert!(why(&mut r, 16).is_some_and(|s| s.contains("food")));
    assert_eq!(r.body.dug, 0);
    r.body.inv.add("bread", 1, None);
    assert!(!why(&mut r, 16).is_some_and(|s| s.contains("food")), "10 hunger points pass the floor");
}

#[test]
fn without_gates_nothing_changes() {
    let mut mock = Mock::new(flat);
    mock.inv.add("stone_pickaxe", 1, None);
    let mut r = Run::new(mock, State::default());
    assert!(!why(&mut r, 16).is_some_and(|s| s.contains("food") || s.contains("ready")));
}

#[test]
fn depth_needs_the_whole_kit_but_shallow_mining_does_not() {
    let mut mock = Mock::new(flat);
    mock.inv.add("bread", 4, None);
    mock.inv.add("stone_pickaxe", 1, None);
    let mut r = gated(mock);
    let reason = why(&mut r, -54).expect("not ready");
    assert!(reason.contains("not ready") && reason.contains("iron armor") && reason.contains("sword"), "{reason}");
    assert_eq!(r.body.dug, 0);
    assert!(!why(&mut r, 16).is_some_and(|s| s.contains("ready")), "iron level needs no kit");
}

#[test]
fn a_full_kit_passes_the_depth_gate() {
    let mut mock = Mock::new(flat);
    kit(&mut mock);
    let mut r = gated(mock);
    assert!(!why(&mut r, -54).is_some_and(|s| s.contains("ready") || s.contains("vulnerable")));
}

#[test]
fn a_vulnerable_bot_at_depth_shelters_and_heals_instead_of_going_on() {
    let mut mock = Mock::new(cave);
    kit(&mut mock);
    mock.armor = 4;
    mock.health = 9.0;
    mock.feet = (0, 60, 0);
    let mut r = gated(mock);
    assert!(r.underground());
    assert!(why(&mut r, -54).is_some_and(|s| s.contains("vulnerable")));
    assert!(r.body.health > 9.0 || r.hurt, "rested (the mock heals while resting)");
    assert_eq!(r.body.dug, 0);
}

#[test]
fn stocking_up_is_hunting_first_only_for_deep_work_and_only_when_short() {
    let mut mock = Mock::new(flat);
    mock.animals = (0..4).map(|i| MockAnimal::new(i + 1, "cow", (6 + i, 64, 4))).collect();
    let want = |n: &str| BTreeMap::from([(n.to_string(), 1)]);
    let mut r = gated(mock);
    assert_eq!(r.stock_first(&want("iron_pickaxe")), Some(BTreeMap::from([("cooked_beef".to_string(), 5)])));
    assert!(r.stock_first(&want("oak_log")).is_none(), "surface work");
    r.gates = Gates::default();
    assert!(r.stock_first(&want("iron_pickaxe")).is_none(), "gate off");
    r.gates = Gates::ON;
    r.body.inv.add("cooked_beef", 5, None);
    assert!(r.stock_first(&want("iron_pickaxe")).is_none(), "stocked");
    let bare = gated(Mock::new(flat));
    assert!(bare.stock_first(&want("iron_pickaxe")).is_none(), "no game in sight: the gate sends it up, not away");
}
