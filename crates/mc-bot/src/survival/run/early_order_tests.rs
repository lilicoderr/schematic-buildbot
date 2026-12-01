//! The early order on the mock world: the steps, the skips, the fall-through and a run that
//! hunts sheep, bakes a bed and cooks the stack.

use super::early_order::{applies, geared, run_early_with, steps, WOOL_FOR_BED};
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
    assert_eq!(names, ["sheep wool", "bed", "cooked meat", "cooked meat", "cooked meat", "cooked meat"]);
    assert_eq!(list[0].1, BTreeMap::from([("white_wool".to_string(), WOOL_FOR_BED)]));
    assert_eq!(list[1].1, BTreeMap::from([("white_bed".to_string(), 1)]));
    // 64 split over the four kinds, sheep first: 16 each
    let kinds: Vec<&str> = list[2..].iter().map(|s| s.1.keys().next().unwrap().as_str()).collect();
    assert_eq!(kinds, ["cooked_mutton", "cooked_beef", "cooked_porkchop", "cooked_chicken"]);
    assert!(list[2..].iter().all(|s| s.1.values().next() == Some(&16)));
}

#[test]
fn a_held_bed_and_other_cooked_meat_skip_their_steps() {
    let have = Inventory::parse("white_bed 1\ncooked_porkchop 40").unwrap();
    let list = steps(&have, 64);
    assert_eq!(list.len(), 4, "the meat is missing: four kinds");
    // 24 missing over four kinds, 6 each; porkchop carries the 40 held too
    assert_eq!(list[0].1, BTreeMap::from([("cooked_mutton".to_string(), 6)]));
    assert_eq!(list[2].1, BTreeMap::from([("cooked_porkchop".to_string(), 46)]));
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
    m.animals = (0..5).map(|i| animal(i + 1, "sheep", (i * 2, 64, 5), true)).chain((0..4).map(|i| animal(10 + i, "cow", (i * 2, 64, -6), true))).chain((0..2).map(|i| animal(20 + i, "pig", (i * 2, 64, -9), true))).chain((0..2).map(|i| animal(30 + i, "chicken", (i * 2, 64, -12), true))).collect();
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
    let meat: u32 = ["cooked_mutton", "cooked_beef", "cooked_porkchop", "cooked_chicken"].iter().map(|m| held.items.get(*m).copied().unwrap_or(0)).sum();
    assert!(meat >= 4, "meat cooked: {:?}\n{}", held.items, lines.borrow().join("\n"));
    let log = lines.borrow();
    let at = |what: &str| log.iter().position(|l| l.starts_with(&format!("early order: {what}")));
    assert!(at("sheep wool") < at("bed") && at("bed") < at("cooked meat"), "{:?}", *log);
    let _ = Outcome::Done;
}

#[test]
fn the_nether_portal_goals_do_not_get_the_order_and_the_gear_goals_do() {
    assert!(!applies(&Goal::NetherReady) && !applies(&Goal::BlazeRods(7)) && !applies(&Goal::EyesOfEnder(12)));
    assert!(!applies(&Goal::StrongholdPortal));
    assert!(applies(&Goal::KillDragon));
}

#[test]
fn an_iron_set_on_or_carried_skips_the_whole_order() {
    let mut m = Mock::new(world);
    m.armor = 15;
    let mut run = Run::new(m, State::default());
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    run.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    assert!(run_early_with(&mut run, &Goal::IronGear, 4, Duration::from_secs(5)).is_ok());
    assert_eq!(run.body.beds_placed, 0);
    assert!(lines.borrow().iter().any(|l| l.contains("skipped")), "{:?}", lines.borrow());
    // carried iron pieces count too, without any armor worn
    let have = Inventory::parse("iron_helmet 1\niron_chestplate 1\niron_leggings 1").unwrap();
    assert!(geared(&have, 0));
    assert!(!geared(&Inventory::parse("iron_helmet 1").unwrap(), 0));
}

#[test]
fn the_order_never_runs_in_the_nether_or_the_end() {
    use crate::survival::nether::dimension::Dim;
    for dim in [Dim::Nether, Dim::End] {
        let mut m = Mock::new(world);
        m.dim = Some(dim);
        let mut run = Run::new(m, State::default());
        let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let probe = lines.clone();
        run.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
        assert!(run_early_with(&mut run, &Goal::IronGear, 4, Duration::from_secs(5)).is_ok());
        assert!(lines.borrow().iter().any(|l| l.contains("not in the Nether")), "{dim:?}: {:?}", lines.borrow());
        assert!(!lines.borrow().iter().any(|l| l.starts_with("early order: sheep")), "{dim:?}: no step ran");
    }
}

#[test]
fn a_reached_meat_stack_is_remembered_and_not_farmed_again() {
    let mut m = Mock::new(world);
    m.inv.add("cooked_beef", 70, None);
    let mut run = Run::new(m, State::default());
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    run.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    assert!(run_early_with(&mut run, &Goal::IronGear, 64, Duration::from_secs(5)).is_ok());
    assert!(run.state.meat_done, "the stack was there: remembered");
    // a later session with the flag in its state file: eating down to nothing starts no meat step
    let mut m = Mock::new(world);
    m.inv.add("cooked_porkchop", 1, None);
    let mut again = Run::new(m, State { meat_done: true, ..State::default() });
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    again.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    assert!(run_early_with(&mut again, &Goal::IronGear, 64, Duration::from_secs(5)).is_ok());
    assert!(!lines.borrow().iter().any(|l| l.contains("cooked meat")), "{:?}", lines.borrow());
    // and the flag survives the state file
    let text = State { meat_done: true, ..State::default() }.to_text();
    assert_eq!(State::parse(&text).map(|s| s.meat_done), Some(true));
    assert_eq!(State::parse(&State::default().to_text()).map(|s| s.meat_done), Some(false));
}
