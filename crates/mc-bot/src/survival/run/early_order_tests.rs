//! The early order on the mock world: the steps, the skips, the fall-through and a run that
//! hunts sheep, bakes a bed and cooks the stack.

use super::early_order::{applies, run_early_with, steps, WOOL_FOR_BED};
use super::body::Body;
use super::mock::{Mock, MockAnimal};
use super::{Outcome, Run, State};
use crate::survival::goal::Goal;
use crate::survival::plan::Inventory;
use crate::watchdog::watchdog;
use crate::world::BlockPos;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

fn world(p: BlockPos) -> &'static str {
    let tree = [(6, 3), (-8, 5), (3, -12)].iter().find_map(|&(x, z)| {
        let (dx, dz) = (p.x - x, p.z - z);
        if dx == 0 && dz == 0 && (64..68).contains(&p.y) {
            return Some("oak_log");
        }
        (dx.abs() <= 1 && dz.abs() <= 1 && (68..70).contains(&p.y)).then_some("oak_leaves")
    });
    match p.y {
        _ if tree.is_some() => tree.unwrap_or("air"),
        y if y >= 64 => "air",
        63 => "grass_block",
        60..=62 => "dirt",
        48 if p.x.rem_euclid(5) == 2 && p.z.rem_euclid(5) == 2 => "coal_ore",
        y if y < -5 => "bedrock",
        _ => "stone",
    }
}

fn animal(id: i32, species: &'static str, at: (i32, i32, i32), white: bool) -> MockAnimal {
    MockAnimal { id, species, at, hp: 4, baby: false, named: false, white }
}

#[test]
fn an_empty_bag_gets_wool_then_a_bed_then_the_meat_stack() {
    let list = steps(&Inventory::default(), 64);
    let names: Vec<&str> = list.iter().map(|s| s.0).collect();
    assert_eq!(names, ["sheep wool", "bed", "cooked meat"]);
    assert_eq!(list[0].1, BTreeMap::from([("white_wool".to_string(), WOOL_FOR_BED)]));
    assert_eq!(list[1].1, BTreeMap::from([("white_bed".to_string(), 1)]));
    assert_eq!(list[2].1, BTreeMap::from([("cooked_beef".to_string(), 64)]));
}

#[test]
fn a_held_bed_and_other_cooked_meat_skip_their_steps() {
    let have = Inventory::parse("white_bed 1\ncooked_porkchop 40").unwrap();
    let list = steps(&have, 64);
    assert_eq!(list.len(), 1, "only the meat is missing");
    assert_eq!(list[0].1, BTreeMap::from([("cooked_beef".to_string(), 24)]));
    let have = Inventory::parse("red_bed 1\ncooked_beef 70").unwrap();
    assert!(steps(&have, 64).is_empty());
}

#[test]
fn only_the_gear_and_dragon_goals_get_the_order() {
    assert!(applies(&Goal::IronGear) && applies(&Goal::DiamondGear) && applies(&Goal::KillDragon));
    assert!(!applies(&Goal::Speedrun));
    assert!(!applies(&Goal::Build(BTreeMap::new())));
}

#[test]
fn no_sheep_in_reach_falls_through_to_the_old_order() {
    let _bound = watchdog(120);
    let mut run = Run::new(Mock::new(world), State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    run.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    assert!(run_early_with(&mut run, &Goal::IronGear, 4, Duration::from_secs(5)).is_ok(), "the goal's own stages follow");
    assert!(lines.borrow().iter().any(|l| l.contains("continuing with the old order")), "{:?}", lines.borrow());
}

#[test]
fn an_empty_bag_hunts_sheep_bakes_a_bed_and_cooks_before_the_iron() {
    let _bound = watchdog(170);
    let mut m = Mock::new(world);
    m.animals = (0..5).map(|i| animal(i + 1, "sheep", (i * 2, 64, 5), true)).chain((0..4).map(|i| animal(10 + i, "cow", (i * 2, 64, -6), true))).collect();
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(150));
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    run.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    // a stack of 4 stands in for 64 so the mock world can cook it (the constant is tested above)
    assert!(run_early_with(&mut run, &Goal::IronGear, 4, Duration::from_secs(140)).is_ok());
    let held = run.body.carried();
    assert!(held.items.iter().any(|(k, n)| k.ends_with("_bed") && *n > 0), "a bed is carried: {:?}
{}", held.items, lines.borrow().join("
"));
    assert!(held.items.get("cooked_beef").copied().unwrap_or(0) >= 4, "meat cooked: {:?}", held.items);
    let log = lines.borrow();
    let at = |what: &str| log.iter().position(|l| l.starts_with(&format!("early order: {what}")));
    assert!(at("sheep wool") < at("bed") && at("bed") < at("cooked meat"), "{:?}", *log);
    let _ = Outcome::Done;
}
