//! The early order on the mock world: the bed step (a lone bed in sight, wool of one colour), the
//! meat steps, the skips and the fall-through.

use super::body::Body;
use super::early_order::{applies, bed_step, geared, logs_step, meat_steps, run_early_with, wool_colour, BEDS, WOOL, WOOL_FOR_BED};
use super::mock::{Mock, MockAnimal};
use super::{Outcome, Run, State};
use crate::survival::goal::Goal;
use crate::survival::plan::Inventory;
use crate::survival::run::protect::Area;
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

/// [`world`] with a lone white bed (two halves) on the grass at x 3..4, z 3.
fn bed_world(p: BlockPos) -> &'static str {
    if p.y == 64 && p.z == 3 && (p.x == 3 || p.x == 4) {
        return "white_bed";
    }
    world(p)
}

fn animal(id: i32, species: &'static str, at: (i32, i32, i32), white: bool) -> MockAnimal {
    MockAnimal { id, species, at, hp: 4, baby: false, named: false, white, wool: 0 }
}

/// A sheep of the wool byte `colour` (0x10 added for sheared ones by the caller).
fn sheep(id: i32, at: (i32, i32, i32), wool: u8) -> MockAnimal {
    MockAnimal { wool, white: wool == 0, ..animal(id, "sheep", at, wool == 0) }
}

fn logged(run: &mut Run<Mock>) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    run.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    lines
}

#[test]
fn the_meat_stack_is_split_over_the_four_kinds_sheep_first() {
    let list = meat_steps(&Inventory::default(), 64);
    assert_eq!(list.len(), 5, "any food animal: rabbit is a kind too");
    let kinds: Vec<&str> = list.iter().map(|s| s.1.keys().next().unwrap().as_str()).collect();
    assert_eq!(kinds, ["cooked_mutton", "cooked_beef", "cooked_porkchop", "cooked_chicken", "cooked_rabbit"]);
    let counts: Vec<u32> = list.iter().map(|s| *s.1.values().next().unwrap()).collect();
    assert_eq!(counts, [13, 13, 13, 13, 12]);
}

#[test]
fn the_first_cooked_piece_is_asked_for_before_the_stack() {
    // round 5 of the live run: the stack of 16 raw mutton took the whole phase and nothing was
    // cooked; one cooked piece first proves the furnace before the stack is hunted
    let _bound = watchdog(120);
    let mut m = Mock::new(world);
    m.animals = (0..3).map(|i| sheep(i + 1, (i * 2, 64, 5), 15)).collect();
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    let _ = run_early_with(&mut run, &Goal::IronGear, 64, Duration::from_secs(60));
    let first = lines.borrow().iter().position(|l| l.contains("first cooked meat"));
    let stack = lines.borrow().iter().position(|l| l.contains("early order: cooked meat"));
    assert!(first.is_some() && (stack.is_none() || first < stack), "{:?}", lines.borrow());
}

#[test]
fn a_held_stack_of_other_cooked_meat_skips_the_steps() {
    let have = Inventory::parse("cooked_porkchop 40").unwrap();
    let list = meat_steps(&have, 64);
    assert_eq!(list.len(), 5, "the meat is missing: five kinds");
    // 24 missing over five kinds, 5 each; porkchop carries the 40 held too
    assert_eq!(list[0].1, BTreeMap::from([("cooked_mutton".to_string(), 5)]));
    assert_eq!(list[2].1, BTreeMap::from([("cooked_porkchop".to_string(), 45)]));
    let have = Inventory::parse("cooked_beef 70").unwrap();
    assert!(meat_steps(&have, 64).is_empty());
}

#[test]
fn any_colour_of_three_makes_its_bed_and_mixed_colours_do_not() {
    assert_eq!(wool_colour(&Inventory::parse("black_wool 3").unwrap()), Some(15));
    assert_eq!(BEDS[15], "black_bed");
    assert_eq!(WOOL[15], "black_wool");
    assert_eq!(wool_colour(&Inventory::parse("white_wool 3").unwrap()), Some(0));
    assert_eq!(wool_colour(&Inventory::parse("white_wool 2\nblack_wool 1").unwrap()), None, "mixed: keep hunting");
    assert_eq!(wool_colour(&Inventory::parse("white_wool 2\nblack_wool 2").unwrap()), None);
    assert_eq!(wool_colour(&Inventory::default()), None);
    assert_eq!(WOOL_FOR_BED, 3);
}

#[test]
fn only_the_gear_goals_get_the_order() {
    // the dragon goal is left out in the ladder integration (its portal stage breaks with the order)
    assert!(applies(&Goal::IronGear) && applies(&Goal::DiamondGear) && !applies(&Goal::KillDragon));
    assert!(!applies(&Goal::Speedrun));
    assert!(!applies(&Goal::Build(BTreeMap::new())));
}

#[test]
fn a_visible_lone_bed_is_taken_instead_of_hunting() {
    let _bound = watchdog(120);
    let mut m = Mock::new(bed_world);
    m.animals = (0..3).map(|i| sheep(i + 1, (i * 2, 64, 9), 0)).collect();
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    assert!(bed_step(&mut run, Duration::from_secs(90)).is_ok());
    assert!(run.carried_bed().is_some(), "a bed is carried: {:?}", lines.borrow());
    assert_eq!(run.body.swings, 0, "no sheep was hit: {:?}", lines.borrow());
    assert!(lines.borrow().iter().any(|l| l.contains("a bed in sight taken")), "{:?}", lines.borrow());
}

#[test]
fn a_protected_bed_is_not_touched() {
    let _bound = watchdog(120);
    let mut m = Mock::new(bed_world);
    m.animals.clear();
    let mut run = Run::new(m, State::default());
    run.protected = vec![Area::new((2, 2), (5, 5))];
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    let _ = bed_step(&mut run, Duration::from_secs(90));
    assert!(run.carried_bed().is_none(), "{:?}", lines.borrow());
    assert_eq!(run.body.dug, 0, "nothing dug: {:?}", lines.borrow());
    assert!(!lines.borrow().iter().any(|l| l.contains("a bed in sight taken")));
}

/// No food animal anywhere (live R11: the beef hunt ended the whole run). The food is searched a
/// bounded number of times, then left out with a line; the run does not end as stuck.
#[test]
fn a_food_animal_nowhere_is_searched_a_bounded_number_of_times_and_left_out() {
    let _bound = watchdog(170);
    let mut m = Mock::new(world);
    m.inv.add("oak_planks", 3, None);
    let mut run = Run::new(m, State::default());
    run.deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(160));
    let lines = logged(&mut run);
    let outcome = run.run(&std::collections::BTreeMap::from([("cooked_beef".to_string(), 1)]));
    assert!(!matches!(outcome, Outcome::Stuck(_)), "{outcome:?}: {:?}", lines.borrow());
    assert!(run.no_prey.contains("beef"), "{:?}", lines.borrow());
    assert!(lines.borrow().iter().any(|l| l.contains("left out")), "{:?}", lines.borrow());
}

#[test]
fn three_black_sheep_give_three_black_wool_and_a_black_bed() {
    let _bound = watchdog(170);
    let mut m = Mock::new(world);
    m.inv.add("oak_planks", 3, None);
    // five sheep: the hunt keeps two of a species alive (breeding stock), so three can be killed
    m.animals = (0..5).map(|i| sheep(i + 1, (i * 2, 64, 5), 15)).collect();
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(160));
    let lines = logged(&mut run);
    assert!(bed_step(&mut run, Duration::from_secs(150)).is_ok(), "{:?}", lines.borrow());
    // the hunt keeps going until one colour has three: the black ones, not white
    assert!(run.body.count("black_wool") >= WOOL_FOR_BED, "{:?}", lines.borrow());
}

#[test]
fn black_wool_in_the_bag_makes_a_black_bed() {
    let _bound = watchdog(170);
    let mut m = Mock::new(world);
    m.inv.add("oak_planks", 4, None);
    m.inv.add("black_wool", 3, None);
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(160));
    let lines = logged(&mut run);
    assert!(bed_step(&mut run, Duration::from_secs(150)).is_ok(), "{:?}", lines.borrow());
    assert_eq!(run.carried_bed().as_deref(), Some("black_bed"), "{:?}", lines.borrow());
}

#[test]
fn the_early_order_is_eight_logs_then_the_wooden_pair_then_the_stone_pair_with_a_furnace() {
    use super::early_order::{LOGS_FIRST, MEAT_PHASE, TOP_UP_LIMIT};
    assert_eq!(LOGS_FIRST, 8, "about 8 logs, a named constant");
    assert_eq!(MEAT_PHASE, Duration::from_secs(120), "the food step is at most 2 minutes");
    assert_eq!(TOP_UP_LIMIT, Duration::from_secs(120), "the later food hunt is bounded too");
    let stone = crate::survival::plan::early::after_bed_stages(&Inventory::default());
    assert!(stone[0].contains_key("stone_pickaxe") && !stone[0].contains_key("furnace"), "the stone tools come first");
    assert!(stone[1].contains_key("furnace"), "then the furnace: {:?}", stone[1]);
}

#[test]
fn the_iron_stage_never_waits_for_beef_once_the_order_runs() {
    use super::early_order::iron_gate_reserve;
    use crate::survival::goal::RESERVE;
    // the iron stages go on without a food top-up: hunger is handled later (bounded)
    let hungry = Inventory::parse("cobblestone 16").unwrap();
    assert_eq!(iron_gate_reserve(Some(RESERVE), &hungry, 8).map(|r| r.food), Some(0));
}

#[test]
fn twenty_logs_in_the_bag_skip_the_logs_step() {
    let _bound = watchdog(60);
    let mut m = Mock::new(world);
    m.inv.add("oak_log", 20, None);
    let mut run = Run::new(m, State::default());
    let lines = logged(&mut run);
    assert!(logs_step(&mut run, Duration::from_secs(5)).is_ok());
    assert!(!lines.borrow().iter().any(|l| l.contains("early order: logs")), "{:?}", lines.borrow());
}

#[test]
fn the_wooden_pair_is_crafted_from_twenty_logs_before_the_bed() {
    let _bound = watchdog(120);
    let mut m = Mock::new(world);
    m.inv.add("oak_log", 20, None);
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    let stage = BTreeMap::from([("wooden_pickaxe".to_string(), 1), ("wooden_sword".to_string(), 1)]);
    assert_eq!(run.run(&stage), Outcome::Done, "{:?}", lines.borrow());
    assert!(run.body.count("wooden_pickaxe") >= 1, "{:?}", lines.borrow());
    assert!(run.body.count("wooden_sword") >= 1, "the sword is crafted with the pickaxe: {:?}", lines.borrow());
}

#[test]
fn the_sword_is_made_from_the_logs_left_after_the_pickaxe() {
    // the live state at the sword step: 17 logs, 1 plank, no stick, the pickaxe already made
    let _bound = watchdog(120);
    let mut m = Mock::new(world);
    m.inv.add("oak_log", 17, None);
    m.inv.add("oak_planks", 1, None);
    m.inv.add("wooden_pickaxe", 1, None);
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    let stage = BTreeMap::from([("wooden_pickaxe".to_string(), 1), ("wooden_sword".to_string(), 1)]);
    assert_eq!(run.run(&stage), Outcome::Done, "{:?}", lines.borrow());
    assert!(run.body.count("wooden_sword") >= 1, "the sword is made: {:?}", lines.borrow());
}

#[test]
fn a_craft_that_puts_nothing_in_the_bag_is_reported_and_not_counted_done() {
    // the live sword loop: the craft said it worked, the bag never grew, and nothing was printed
    let _bound = watchdog(120);
    let mut m = Mock::new(world);
    m.inv.add("oak_log", 17, None);
    m.inv.add("oak_planks", 1, None);
    m.inv.add("wooden_pickaxe", 1, None);
    m.silent_craft = true;
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    let stage = BTreeMap::from([("wooden_sword".to_string(), 1)]);
    let out = run.run(&stage);
    assert_ne!(out, Outcome::Done, "{:?}", lines.borrow());
    assert!(lines.borrow().iter().any(|l| l.contains("crafted no")), "{:?}", lines.borrow());
}

#[test]
fn any_sword_held_counts_for_the_early_sword() {
    use super::early_order::sword_held;
    assert!(sword_held(&Inventory::parse("wooden_sword 1").unwrap()));
    assert!(sword_held(&Inventory::parse("iron_sword 1").unwrap()));
    assert!(!sword_held(&Inventory::parse("wooden_pickaxe 1\noak_planks 2").unwrap()));
}

#[test]
fn the_sheep_hunt_stops_at_dusk_so_the_shelter_comes_first() {
    let _bound = watchdog(120);
    let mut m = Mock::new(world);
    m.time = Some(13_000);
    m.animals = (0..5).map(|i| sheep(i + 1, (i * 2, 64, 5), 15)).collect();
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    assert!(bed_step(&mut run, Duration::from_secs(90)).is_ok());
    assert_eq!(run.body.swings, 0, "no sheep was hunted at dusk: {:?}", lines.borrow());
    assert!(lines.borrow().iter().any(|l| l.contains("dusk")), "{:?}", lines.borrow());
}

#[test]
fn sheared_sheep_are_never_hunted_for_wool() {
    let _bound = watchdog(120);
    let mut m = Mock::new(world);
    m.animals = (0..5).map(|i| sheep(i + 1, (i * 2, 64, 5), 0x10 | 15)).collect();
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    assert!(bed_step(&mut run, Duration::from_secs(90)).is_ok());
    assert_eq!(run.body.swings, 0, "no sheared sheep was hit: {:?}", lines.borrow());
    assert!(run.carried_bed().is_none());
}

#[test]
fn a_bed_step_with_no_sheep_falls_through_with_a_log_line() {
    let _bound = watchdog(120);
    let mut m = Mock::new(world);
    m.animals.clear();
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(100));
    let lines = logged(&mut run);
    assert!(bed_step(&mut run, Duration::from_secs(90)).is_ok(), "the order goes on");
    assert!(run.carried_bed().is_none());
    assert!(lines.borrow().iter().any(|l| l.contains("early order: bed")), "{:?}", lines.borrow());
}

#[test]
fn an_iron_set_on_or_carried_skips_the_whole_order() {
    let mut m = Mock::new(world);
    m.armor = 15;
    let mut run = Run::new(m, State::default());
    let lines = logged(&mut run);
    assert!(run_early_with(&mut run, &Goal::IronGear, 4, Duration::from_secs(5)).is_ok());
    assert!(lines.borrow().iter().any(|l| l.contains("skipped")), "{:?}", lines.borrow());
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
        let lines = logged(&mut run);
        assert!(run_early_with(&mut run, &Goal::IronGear, 4, Duration::from_secs(5)).is_ok());
        assert!(lines.borrow().iter().any(|l| l.contains("not in the Nether")), "{dim:?}: {:?}", lines.borrow());
        assert!(!lines.borrow().iter().any(|l| l.starts_with("early order: bed")), "{dim:?}: no step ran");
    }
}

#[test]
fn a_reached_meat_stack_is_remembered_and_not_farmed_again() {
    let mut m = Mock::new(world);
    m.inv.add("cooked_beef", 70, None);
    let mut run = Run::new(m, State::default());
    assert!(run_early_with(&mut run, &Goal::IronGear, 64, Duration::from_secs(5)).is_ok());
    assert!(run.state.meat_done, "the stack was there: remembered");
    let text = State { meat_done: true, ..State::default() }.to_text();
    assert_eq!(State::parse(&text).map(|s| s.meat_done), Some(true));
    assert_eq!(State::parse(&State::default().to_text()).map(|s| s.meat_done), Some(false));
    let _ = Outcome::Done;
}

#[test]
fn the_iron_gate_drops_the_meat_top_up_once_a_piece_is_carried_or_hunger_is_safe() {
    use super::early_order::iron_gate_reserve;
    use crate::survival::goal::RESERVE;
    // no cooked piece and hungry: the iron stages still run without the food top-up (the later
    // hunt, bounded, is what feeds the bot)
    let hungry = Inventory::parse("cobblestone 64").unwrap();
    assert_eq!(iron_gate_reserve(Some(RESERVE), &hungry, 8).map(|r| r.food), Some(0));
    // one cooked piece carried: the stage asks for no beef
    let one = Inventory::parse("cooked_mutton 1").unwrap();
    assert_eq!(iron_gate_reserve(Some(RESERVE), &one, 8).map(|r| r.food), Some(0));
    // no piece, but hunger is safe: the same
    assert_eq!(iron_gate_reserve(Some(RESERVE), &hungry, 19).map(|r| r.food), Some(0));
    // the other reserve parts are kept
    let gate = iron_gate_reserve(Some(RESERVE), &one, 8).unwrap();
    assert_eq!((gate.blocks, gate.torches, gate.arrows), (RESERVE.blocks, RESERVE.torches, RESERVE.arrows));
    assert_eq!(iron_gate_reserve(None, &one, 8), None);
}

#[test]
fn the_gated_iron_stage_asks_for_no_beef_and_the_ungated_one_does() {
    use crate::survival::goal::RESERVE;
    let have = Inventory::parse("cooked_mutton 1\ncobblestone 64").unwrap();
    let gate = super::early_order::iron_gate_reserve(Some(RESERVE), &have, 8);
    let gated = Goal::IronGear.stages_with(&have, gate, false);
    assert!(!gated[0].contains_key("cooked_beef"), "{:?}", gated[0]);
    let open = Goal::IronGear.stages_with(&have, Some(RESERVE), false);
    assert_eq!(open[0].get("cooked_beef"), Some(&11), "{:?}", open[0]);
    assert!(gated[0].contains_key("iron_pickaxe") && gated[1].contains_key("shield"), "lead order: pickaxe, then shield");
    assert!(gated.iter().all(|st| !st.contains_key("cooked_beef")), "no stage asks for beef once the gate is open");
}

/// Lead's order: the food step takes only the animals in sight. With none in sight it ends at once
/// (no walk to find game) and the order goes on.
#[test]
fn the_food_step_takes_only_animals_in_sight_and_does_not_walk_to_find_them() {
    let _bound = watchdog(120);
    let mut m = Mock::new(world);
    m.animals.clear();
    let mut run = Run::new(m, State::default());
    let lines = logged(&mut run);
    let start = Instant::now();
    assert!(run_early_with(&mut run, &Goal::IronGear, 12, Duration::from_secs(60)).is_ok());
    assert!(start.elapsed() < Duration::from_secs(60), "no long search: {:?}", lines.borrow());
    assert!(lines.borrow().iter().any(|l| l.contains("no animal in sight")), "{:?}", lines.borrow());
    assert!(!run.hunt_in_sight, "the flag is put back after the step");
}

/// Lead's order: the later food hunt runs only when hunger is low or no cooked meat is carried.
#[test]
fn the_later_food_hunt_waits_for_hunger_or_an_empty_bag() {
    use super::early_order::top_up_after_iron;
    let _bound = watchdog(120);
    // fed and carrying cooked meat: no hunt at all
    let mut m = Mock::new(world);
    m.inv.add("cooked_beef", 4, None);
    m.animals.clear();
    m.hunger = 20;
    let mut run = Run::new(m, State::default());
    let lines = logged(&mut run);
    assert!(top_up_after_iron(&mut run, 12).is_ok());
    assert!(!lines.borrow().iter().any(|l| l.contains("later food hunt")), "{:?}", lines.borrow());
    // hungry: the hunt runs (bounded)
    let mut m = Mock::new(world);
    m.inv.add("cooked_beef", 4, None);
    m.animals.clear();
    m.hunger = 10;
    let mut run = Run::new(m, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(150));
    let lines = logged(&mut run);
    assert!(top_up_after_iron(&mut run, 12).is_ok());
    assert!(lines.borrow().iter().any(|l| l.contains("later food hunt")), "{:?}", lines.borrow());
}
