//! The whole loop on synthetic worlds.

use super::mock::Mock;
use super::{Body, Outcome, Run, State};
use crate::watchdog::{watchdog, Watchdog};
use crate::world::BlockPos;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// A tree near the start: trunk of four logs with a leaf cap.
fn tree(p: BlockPos, at: (i32, i32), species: &'static str) -> Option<&'static str> {
    let (dx, dz) = (p.x - at.0, p.z - at.1);
    let (log, leaves) = match species {
        "birch" => ("birch_log", "birch_leaves"),
        _ => ("oak_log", "oak_leaves"),
    };
    if dx == 0 && dz == 0 && (64..68).contains(&p.y) {
        return Some(log);
    }
    (dx.abs() <= 1 && dz.abs() <= 1 && (67..69).contains(&p.y)).then_some(leaves)
}

fn ground(p: BlockPos) -> &'static str {
    match p.y {
        y if y >= 64 => "air",
        63 => "grass_block",
        60..=62 => "dirt",
        // a lava lake and gravel the miner has to work around
        16..=18 if (5..9).contains(&p.x) && (-20..20).contains(&p.z) => "lava",
        30 if p.x.rem_euclid(6) == 0 => "gravel",
        48 if p.x.rem_euclid(5) == 2 && p.z.rem_euclid(5) == 2 => "coal_ore",
        16 | 17 if p.x.rem_euclid(5) == 3 && p.z.rem_euclid(5) == 3 => "iron_ore",
        y if y < -5 => "bedrock",
        _ => "stone",
    }
}

fn oaks(p: BlockPos) -> &'static str {
    [(6, 3), (-8, 5), (3, -12)].iter().find_map(|&t| tree(p, t, "oak")).unwrap_or_else(|| ground(p))
}

fn far_birches(p: BlockPos) -> &'static str {
    [(75, 10), (78, 4), (80, 14)].iter().find_map(|&t| tree(p, t, "birch")).unwrap_or_else(|| ground(p))
}

fn want(item: &str, n: u32) -> BTreeMap<String, u32> {
    BTreeMap::from([(item.to_string(), n)])
}

fn run(mock: Mock, state: State) -> Run<Mock> {
    let mut run = Run::new(mock, state);
    // a loop that does not finish fails the test instead of hanging it; the deadline is only
    // looked at between moves, so every test also binds a `watchdog`
    run.deadline = Some(Instant::now() + Duration::from_secs(150));
    run.log = Box::new(|line| println!("{line}"));
    // libtest gives every test its own thread: the bound is disarmed when that thread ends
    BOUND.with(|b| *b.borrow_mut() = Some(watchdog(170)));
    run
}

thread_local! {
    static BOUND: std::cell::RefCell<Option<Watchdog>> = const { std::cell::RefCell::new(None) };
}

#[test]
fn from_nothing_to_iron_ingots() {
    let mut r = run(Mock::new(oaks), State::default());
    assert_eq!(r.run(&want("iron_ingot", 3)), Outcome::Done);
    assert!(r.body.count("iron_ingot") >= 3);
}

#[test]
fn another_wood_far_away_serves() {
    let mut r = run(Mock::new(far_birches), State::default());
    assert_eq!(r.run(&want("stone_pickaxe", 1)), Outcome::Done);
}

#[test]
fn dies_recovers_and_finishes() {
    let mut mock = Mock::new(oaks);
    mock.die_at_dig = Some(40);
    let mut r = run(mock, State::default());
    assert_eq!(r.run(&want("iron_ingot", 3)), Outcome::Done);
    assert_eq!(r.body.deaths, 1);
}

#[test]
fn a_lost_connection_resumes_from_the_saved_state() {
    let mut mock = Mock::new(oaks);
    mock.lose_at_dig = Some(30);
    let mut r = run(mock, State::default());
    assert!(matches!(r.run(&want("iron_ingot", 3)), Outcome::Interrupted(_)));
    let saved = State::parse(&r.state.to_text()).unwrap();
    let mut again = run(r.body, saved);
    assert_eq!(again.run(&want("iron_ingot", 3)), Outcome::Done);
}

#[test]
fn a_full_inventory_goes_into_a_chest() {
    let mut mock = Mock::new(oaks);
    mock.slots = 12;
    for junk in ["poppy", "dandelion", "oxeye_daisy", "cornflower", "allium", "fern"] {
        mock.inv.add(junk, 1, None);
    }
    let mut r = run(mock, State::default());
    assert_eq!(r.run(&want("cobblestone", 30)), Outcome::Done);
    assert!(!r.state.chests.is_empty());
    // mining on after storing: the chest stays where it is, with what it holds
    assert_eq!(r.run(&want("stone_pickaxe", 1)), Outcome::Done);
    for (c, items) in r.state.chests.clone() {
        let at = BlockPos::new(c.0, c.1, c.2);
        assert_eq!(r.body.block(at), Some("chest"), "the chest was broken");
        let held = r.body.chests.get(&at).cloned().unwrap_or_default();
        assert!(items.iter().all(|(i, n)| held.get(i).copied().unwrap_or(0) == *n), "{items:?} {held:?}");
    }
}

/// The start is the bottom of a pond two deep.
fn pond(p: BlockPos) -> &'static str {
    let inside = p.x.abs() <= 3 && p.z.abs() <= 3;
    match p.y {
        62 | 63 if inside => "water",
        61 if inside => "dirt",
        _ => oaks(p),
    }
}

#[test]
fn gets_out_of_water_and_carries_on() {
    let mut mock = Mock::new(pond);
    mock.feet = (0, 62, 0);
    let mut r = run(mock, State::default());
    assert_eq!(r.run(&want("wooden_pickaxe", 1)), Outcome::Done);
}

/// The start is a stump in the middle of a wide pond.
fn stump(p: BlockPos) -> &'static str {
    let (x, z) = (p.x.abs(), p.z.abs());
    match p.y {
        62 | 63 if x == 0 && z == 0 => "stone",
        62 | 63 if x <= 4 && z <= 4 => "water",
        _ => oaks(p),
    }
}

#[test]
fn swims_from_a_stump_in_a_pond() {
    let mut r = run(Mock::new(stump), State::default());
    assert_eq!(r.run(&want("wooden_pickaxe", 1)), Outcome::Done);
}

#[test]
fn comes_down_from_a_tree_top() {
    let mut mock = Mock::new(oaks);
    // a lone leaf block five above the ground
    mock.changed.insert(BlockPos::new(0, 68, 0), "oak_leaves");
    mock.feet = (0, 69, 0);
    let mut r = run(mock, State::default());
    assert_eq!(r.run(&want("wooden_pickaxe", 1)), Outcome::Done);
}

#[test]
fn what_needs_a_person_is_reported() {
    let mut r = run(Mock::new(oaks), State::default());
    let outcome = r.run(&want("ender_pearl", 1));
    assert!(matches!(outcome, Outcome::NeedsPerson(_)), "{outcome:?}");
}

#[test]
fn smelting_and_table_crafts_keep_their_stations() {
    use crate::survival::plan::{plan, Inventory};
    let p = plan(&want("iron_ingot", 3), &Inventory::default());
    let kept = super::task::stations_wanted(&p);
    assert!(kept.contains(&"furnace".to_string()) && kept.contains(&"crafting_table".to_string()), "{kept:?}");
    assert!(super::task::stations_wanted(&plan(&want("oak_planks", 4), &Inventory::default())).is_empty());
}

#[test]
fn a_status_line_is_printed_once_a_minute() {
    use std::{cell::RefCell, rc::Rc};
    let lines = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut r = Run::new(Mock::new(oaks), State::default());
    let sink = lines.clone();
    r.log = Box::new(move |l| sink.borrow_mut().push(l.to_string()));
    r.task_label = "gather 1 x oak_log".into();
    r.upkeep().unwrap();
    r.upkeep().unwrap();
    let got = lines.borrow();
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with("status: at 0 64 0") && got[0].contains("gather 1 x oak_log"), "{got:?}");
}

#[test]
fn gathering_cobblestone_costs_little_per_block() {
    let mut mock = Mock::new(oaks);
    mock.inv.add("wooden_pickaxe", 1, Some(59));
    mock.inv.add("wooden_sword", 1, Some(59));
    let mut r = run(mock, State::default());
    assert_eq!(r.run(&want("cobblestone", 10)), Outcome::Done);
    let looks = r.body.looks.get();
    let nodes = super::path::nodes_expanded();
    println!("cobblestone x10: {looks} looks, {nodes} A* nodes ({} per block)", nodes / 10);
    // Was 12.9M (1.3M per block) when every block was planned for; blocks within reach are now just broken.
    assert!(looks < 3_000_000, "{looks} looks for 10 blocks");
}

/// A stone sword wanted with nothing carried: the plan digs for cobblestone, so a wooden sword
/// must be made before the first dig (the guard in `sword_first` used to skip it for any sword).
#[test]
fn a_stone_sword_want_still_makes_the_wooden_sword_before_digging() {
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let mut run = run(Mock::new(oaks), State::default());
    let probe = lines.clone();
    run.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let outcome = run.run(&want("stone_sword", 1));
    let lines = lines.borrow();
    let wooden = lines.iter().position(|l| l.contains("craft 1 x wooden_sword"));
    let dig = lines.iter().position(|l| l.contains("gather") && l.contains("cobblestone"));
    assert!(wooden.is_some() && dig.is_none_or(|d| wooden < Some(d)), "{outcome:?}\n{lines:#?}");
}

/// Nether and End have no oak to cut: `sword_first` makes no attempt there, though a dig is planned.
#[test]
fn sword_first_makes_no_attempt_in_the_nether() {
    let mut mock = Mock::new(oaks);
    mock.dim = Some(crate::survival::nether::dimension::Dim::Nether);
    let mut run = run(mock, State::default());
    let mut tries = 0;
    run.sword_first(&want("stone_sword", 1), &mut tries).unwrap();
    assert_eq!(tries, 0);
}

/// At night an unarmed bot does not walk out to cut wood for a sword: the night rules keep it in.
#[test]
fn sword_first_makes_no_attempt_unarmed_at_night() {
    let mut mock = Mock::new(oaks);
    mock.time = Some(18_000);
    let mut run = run(mock, State::default());
    let mut tries = 0;
    run.sword_first(&want("stone_sword", 1), &mut tries).unwrap();
    assert_eq!(tries, 0);
}

/// Control for the two tests above: by day in the Overworld the attempt is made.
#[test]
fn sword_first_makes_an_attempt_by_day_in_the_overworld() {
    let mut run = run(Mock::new(oaks), State::default());
    let mut tries = 0;
    run.sword_first(&want("stone_sword", 1), &mut tries).unwrap();
    assert_eq!(tries, 1);
}

/// Live R13: the gather of cobblestone ran 21 minutes with no item gained and no step taken, and
/// nothing said why. With no progress past the limit, the task says so and gives up.
#[test]
fn a_gathering_with_no_progress_says_why_and_gives_up() {
    let mut mock = Mock::new(oaks);
    mock.inv.add("wooden_pickaxe", 1, Some(59));
    mock.inv.add("wooden_sword", 1, Some(59));
    let mut r = run(mock, State::default());
    r.no_progress_limit = Duration::ZERO;
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let outcome = r.run(&want("cobblestone", 10));
    assert_ne!(outcome, Outcome::Done, "{:?}", lines.borrow());
    assert!(lines.borrow().iter().any(|l| l.contains("no item gained and no step taken")), "{:?}", lines.borrow());
}

/// Live R14: the 90 s watchdog covered gathering only. A hunt, a walk, a craft or a smelt that
/// makes no step and gains nothing for the limit now gives up the same way; a step or a change in
/// the count restarts the clock.
#[test]
fn every_wait_gives_up_after_the_no_progress_limit_and_a_step_restarts_it() {
    use super::ctx::Progress;
    let mut r = run(Mock::new(oaks), State::default());
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let feet = r.body.feet();
    let ago = Instant::now() - (r.no_progress_limit + Duration::from_secs(30));
    // a hunt with no step and no animal gained: given up, and the line says which wait it was
    let mut hunt = Progress::new(feet, 0);
    hunt.at = ago;
    assert!(r.stalled(&mut hunt, feet, 0, "hunt:beef"));
    assert!(lines.borrow().iter().any(|l| l.contains("hunt:beef") && l.contains("no item gained and no step taken")), "{:?}", lines.borrow());
    // a step taken restarts the clock
    let mut walk = Progress::new(feet, 0);
    walk.at = ago;
    assert!(!r.stalled(&mut walk, (feet.0 + 1, feet.1, feet.2), 0, "walk"));
    // a count gained restarts it too (a craft or a smelt output)
    let mut craft = Progress::new(feet, 0);
    craft.at = ago;
    assert!(!r.stalled(&mut craft, feet, 1, "craft:stone_pickaxe"));
}
