//! The night policy on the mock world.

use super::mock::Mock;
use super::{Body, Run, State};
use crate::world::BlockPos;

fn flat(p: BlockPos) -> &'static str {
    if p.y >= 64 { "air" } else { "stone" }
}

/// A hill to the east: solid from x 1 on.
fn hill(p: BlockPos) -> &'static str {
    if p.y >= 64 && p.x < 1 { "air" } else { "stone" }
}

fn run(terrain: fn(BlockPos) -> &'static str, time: i64, blocks: u32) -> Run<Mock> {
    let mut m = Mock::new(terrain);
    m.time = Some(time);
    m.inv.add("cobblestone", blocks, None);
    let mut r = Run::new(m, State::default());
    // the hut is a live-checked fallback: these tests run with it on (play has it off, see the
    // test below)
    r.hut_ok = true;
    r
}

/// Flat ground in a forest: leaves overhead, not a cave.
fn leafy(p: BlockPos) -> &'static str {
    if p.y == 66 {
        "oak_leaves"
    } else {
        flat(p)
    }
}

#[test]
fn at_night_under_forest_leaves_the_bot_takes_its_shelter_step() {
    // round 2 of the live run: no "dusk" line all night while the bot hunted in the open
    let mut r = run(leafy, 13_000, 10);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(format!("{:?}", lines.borrow()).contains("sheltering"), "{:?}", lines.borrow());
}

#[test]
fn at_night_an_upkeep_inside_a_long_hunt_takes_the_shelter_step() {
    // round 4 of the live run: the mutton hunt ran for hours with no round in between, so the
    // night check (made between rounds) never came; a step's upkeep must check the night too
    let mut r = run(leafy, 13_000, 10);
    r.body.dim = Some(crate::survival::nether::dimension::Dim::Overworld);
    r.prepare = true;
    let lines = logs_of(&mut r);
    r.upkeep().unwrap();
    assert!(format!("{:?}", lines.borrow()).contains("sheltering"), "{:?}", lines.borrow());
}

#[test]
fn a_weak_bot_digs_into_a_hill_before_dusk_and_waits_for_dawn() {
    let mut r = run(hill, 11_700, 5);
    r.mind_night().unwrap();
    assert!(r.body.time.unwrap() >= 23_000, "waited for dawn: {:?}", r.body.time);
    assert_eq!(r.body.feet, (1, 64, 0), "slept inside the hill");
    assert_eq!(r.body.get(BlockPos::new(2, 64, 0)), "stone");
    assert_eq!(r.body.deaths, 0);
}

/// Flat ground with a lava lake two to three blocks under it (the stair must not reach it).
fn lava_below(p: BlockPos) -> &'static str {
    if p.y <= 62 && p.y >= 60 && p.x.abs() <= 6 && p.z.abs() <= 6 {
        return "lava";
    }
    flat(p)
}

/// Flat ground with a cave void under the first step of the stair (x 1, y 61..62).
fn cave_below(p: BlockPos) -> &'static str {
    if p.x == 1 && p.z == 0 && (61..=62).contains(&p.y) {
        return "air";
    }
    flat(p)
}

/// Flat ground with gravel just over the first step (it would fall on the bot).
fn gravel_overhead(p: BlockPos) -> &'static str {
    if p.x == 1 && p.z == 0 && p.y == 65 {
        return "gravel";
    }
    flat(p)
}

fn logs_of(r: &mut Run<Mock>) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    lines
}

#[test]
fn on_flat_ground_it_digs_a_stair_down_seals_it_and_climbs_out_at_dawn() {
    let mut r = run(flat, 12_100, 20);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(lines.borrow().iter().any(|l| l.starts_with("dusk")), "{:?}", lines.borrow());
    assert!(r.body.time.unwrap() >= 23_000, "waited for dawn: {:?}", lines.borrow());
    // back on the surface, on the cell it dug from
    assert_eq!(r.body.feet, (0, 64, 0), "{:?}", lines.borrow());
    // the stair went down two or three steps: the first step is dug, and it was not a hut
    assert_eq!(r.body.get(BlockPos::new(1, 63, 0)), "air");
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "air", "no roof: no hut");
    // the bot never dug straight down under its feet
    assert_eq!(r.body.get(BlockPos::new(0, 63, 0)), "stone");
    // three steps down; the seal above the deepest step was opened again at dawn
    assert_eq!(r.body.get(BlockPos::new(3, 61, 0)), "air");
    assert_eq!(r.body.get(BlockPos::new(2, 62, 0)), "air", "the seal is opened at dawn");
    assert_eq!(r.body.deaths, 0);
}

#[test]
fn a_staircase_is_refused_over_lava_and_the_bot_builds_a_hut() {
    let mut r = run(lava_below, 12_100, 20);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(lines.borrow().iter().any(|l| l.contains("no staircase down here")), "{:?}", lines.borrow());
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "a hut was made instead: {:?}", lines.borrow());
    assert_eq!(r.body.get(BlockPos::new(1, 63, 0)), "stone", "nothing dug down the stair");
}

/// The stair refused toward the hazard goes down another side: the hazard cell is never dug.
#[test]
fn a_cave_void_under_one_side_is_not_dug_into() {
    let mut r = run(cave_below, 12_100, 20);
    r.mind_night().unwrap();
    assert_eq!(r.body.get(BlockPos::new(1, 63, 0)), "stone", "the stair was not dug into the void");
    assert_eq!(r.body.get(BlockPos::new(1, 62, 0)), "air", "the void is still there, untouched");
    assert_eq!(r.body.feet, (0, 64, 0), "back on the surface at dawn");
}

#[test]
fn gravel_overhead_on_one_side_is_not_dug_under() {
    let mut r = run(gravel_overhead, 12_100, 20);
    r.mind_night().unwrap();
    assert_eq!(r.body.get(BlockPos::new(1, 63, 0)), "stone", "no step under the gravel");
    assert_eq!(r.body.get(BlockPos::new(1, 65, 0)), "gravel", "the gravel stays where it is");
    assert_eq!(r.body.feet, (0, 64, 0), "back on the surface at dawn");
}

#[test]
fn an_armored_bot_or_a_bright_day_does_not_shelter() {
    let mut r = run(flat, 12_100, 20);
    r.body.armor = 15;
    r.mind_night().unwrap();
    assert_eq!(r.body.time, Some(12_100));
    let mut r = run(flat, 5_000, 20);
    r.mind_night().unwrap();
    assert_eq!(r.body.time, Some(5_000));
}

#[test]
fn there_is_no_night_to_hide_from_in_the_nether_or_the_end() {
    use crate::survival::nether::dimension::Dim;
    for dim in [Dim::Nether, Dim::End] {
        let mut r = run(flat, 14_000, 20);
        r.body.dim = Some(dim);
        r.mind_night().unwrap();
        assert_eq!(r.body.time, Some(14_000), "{dim:?}: no waiting");
        assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "air", "{dim:?}: no hut");
    }
}

#[test]
fn respawning_into_the_night_shelters_at_once() {
    let mut r = run(lava_below, 14_000, 0);
    r.body.inv.add("cobblestone", 20, None);
    r.body.spill = None;
    r.body.feet = (3, 64, 3);
    r.body.inv.add("cobblestone", 0, None);
    r.body.respawn().unwrap();
    r.body.inv.add("cobblestone", 20, None); // the respawn emptied the bag; the test stocks it
    r.mind_night().unwrap();
    assert!(r.body.time.unwrap() >= 23_000);
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone");
}

#[test]
fn an_empty_bag_digs_its_own_stair_and_seals_it_with_the_drops() {
    // no block carried at dusk: the stair is dug first, its drops are picked up and seal the door
    let mut r = run(flat, 12_100, 0);
    r.body.inv.add("wooden_pickaxe", 1, None);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(r.body.time.unwrap() >= 23_000, "{:?}", lines.borrow());
    assert_eq!(r.body.feet, (0, 64, 0), "back on the surface at dawn: {:?}", lines.borrow());
    assert_eq!(r.body.get(BlockPos::new(1, 63, 0)), "air", "the first step was dug: {:?}", lines.borrow());
    assert_eq!(r.shelter_failed, None, "a shelter was made: {:?}", lines.borrow());
}

/// Bedrock under the surface: nothing soft to dig, so no shelter can be made from the ground.
fn bedrock_floor(p: BlockPos) -> &'static str {
    if p.y >= 64 { "air" } else { "bedrock" }
}

#[test]
fn the_early_order_keeps_ten_placeable_blocks_from_the_start_of_the_day() {
    // the owner's rule: a reserve of placeable blocks from the start, not only from late afternoon;
    // on open ground (nothing soft beside the bot) the stone is mined by walking to it
    use super::night::SPARE_BLOCKS;
    let mut r = run(flat, 1_000, 0);
    r.body.inv.add("wooden_pickaxe", 1, None);
    r.prepare = true;
    r.prepare_blocks().unwrap();
    let spare: u32 = crate::survival::run::ctx::SCAFFOLD.iter().map(|s| r.body.count(s)).sum();
    assert!(spare >= SPARE_BLOCKS, "{spare} placeable blocks, want {SPARE_BLOCKS}");
}

#[test]
fn the_spare_blocks_are_gathered_from_late_afternoon_on_and_not_by_day() {
    use super::night::SPARE_BLOCKS;
    let mut r = run(flat, 9_500, 0);
    r.body.inv.add("wooden_pickaxe", 1, None);
    r.prepare_blocks().unwrap();
    let spare: u32 = crate::survival::run::ctx::SCAFFOLD.iter().map(|s| r.body.count(s)).sum();
    assert!(spare >= SPARE_BLOCKS, "{spare}");
    let mut r = run(flat, 5_000, 0);
    r.prepare_blocks().unwrap();
    assert_eq!(r.body.dug, 0, "no digging for the spare blocks by day");
}

#[test]
fn no_room_for_a_hut_the_bot_stands_sealed_on_a_column() {
    // bedrock: no stair. A hut needs ten blocks (walls, the jump-placed east roof, the roof over
    // the bot); with twelve it is built on the ground and roofed from a jump. (A column needs more
    // than the hut, so three blocks give no sealed shelter at all.)
    let mut r = run(bedrock_floor, 12_100, 12);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(r.body.time.unwrap() >= 23_000, "waited for dawn: {:?}", lines.borrow());
    assert_eq!(r.body.feet.1, 64, "stayed on the ground in the hut: {:?}", lines.borrow());
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "roof over the bot: {:?}", lines.borrow());
    assert_eq!(r.shelter_failed, None, "a shelter was made: {:?}", lines.borrow());
    assert_eq!(r.body.deaths, 0);
}

#[test]
fn a_failed_shelter_is_tried_again_when_more_blocks_come() {
    let mut r = run(bedrock_floor, 12_100, 2);
    r.mind_night().unwrap();
    assert_eq!(r.shelter_failed, Some(0), "two blocks: no shelter");
    assert_eq!(r.body.time, Some(12_100));
    // the same spot with the same blocks is not tried again ...
    r.mind_night().unwrap();
    assert_eq!(r.body.time, Some(12_100), "no second try without a change");
    // ... but with more blocks it is
    r.body.inv.add("cobblestone", 8, None);
    r.mind_night().unwrap();
    assert!(r.body.time.unwrap() >= 23_000, "the second try sheltered");
}

#[test]
fn without_blocks_it_goes_on_and_does_not_retry_all_night() {
    let mut r = run(bedrock_floor, 13_000, 0);
    r.mind_night().unwrap();
    assert_eq!(r.body.time, Some(13_000));
    assert_eq!(r.shelter_failed, Some(0));
}

/// A hill to the east with coal in the rock beside a staircase going east and down.
fn coal_hill(p: BlockPos) -> &'static str {
    if p.y >= 64 && p.x < 1 {
        "air"
    } else if p.z == 1 && p.y <= 62 && p.x >= 3 && (p.x + p.y) % 2 == 0 {
        "coal_ore"
    } else {
        "stone"
    }
}

fn miner(hurt: f32, mob_at_dig: Option<u32>) -> Run<Mock> {
    let mut r = run(coal_hill, 11_700, 5);
    r.body.inv.add("wooden_pickaxe", 1, None);
    r.body.inv.add("torch", 6, None);
    r.body.health = hurt;
    r.body.mob_at_dig = mob_at_dig;
    r.wanted.insert("coal".into(), 4);
    r
}

/// No dug cell below the hill touches the open air (the door and the shelter aside).
fn sealed_from_the_sky(r: &Run<Mock>) -> bool {
    r.body.changed.iter().filter(|(p, n)| **n == "air" && p.x >= 2).all(|(p, _)| {
        crate::survival::run::safety::SIDES.iter().all(|&s| !(p.offset(s).y >= 64 && p.offset(s).x < 1))
    })
}

#[test]
fn a_night_in_the_hill_digs_a_staircase_and_mines_the_coal() {
    let mut r = miner(20.0, None);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(r.body.time.unwrap() >= 23_000, "{:?}", lines.borrow());
    assert!(r.body.dug >= 12, "dug {}: {:?}", r.body.dug, lines.borrow());
    assert!(r.body.count("coal") >= 3, "coal {}", r.body.count("coal"));
    assert!(r.body.count("cobblestone") > 5, "the stone came along");
    assert!(sealed_from_the_sky(&r));
    assert_eq!(r.body.deaths, 0);
    // dawn: back at the shelter, the door open
    assert_eq!(r.body.feet, (1, 64, 0));
    assert_eq!(r.body.get(BlockPos::new(0, 64, 0)), "air");
}

#[test]
fn the_staircase_never_goes_straight_down_and_stays_in_the_dry_rock() {
    // the mock asserts on both: a straight dig or one next to liquid panics
    fn wet(p: BlockPos) -> &'static str {
        if p.y == 61 && p.x >= 4 { "water" } else { coal_hill(p) }
    }
    let mut m = Mock::new(wet);
    m.time = Some(11_700);
    m.inv.add("cobblestone", 5, None);
    m.inv.add("wooden_pickaxe", 1, None);
    let mut r = Run::new(m, State::default());
    r.wanted.insert("coal".into(), 4);
    r.mind_night().unwrap();
    assert!(r.body.time.unwrap() >= 23_000);
    assert!(r.body.dug >= 3);
}

#[test]
fn a_mob_in_the_tunnel_seals_the_bot_in_and_ends_the_digging() {
    let mut r = miner(20.0, Some(8));
    let said = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let probe = said.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push_str(l));
    r.mind_night().unwrap();
    assert!(said.borrow().contains("sealing in"), "{}", said.borrow());
    assert!(r.body.dug <= 12, "no more digging after the mob: {}", r.body.dug);
    assert!(r.body.time.unwrap() >= 23_000);
    assert_eq!(r.body.deaths, 0);
}

#[test]
fn a_hurt_bot_heals_sealed_in_and_then_goes_on() {
    let mut r = miner(8.0, None);
    r.mind_night().unwrap();
    assert!(r.body.health >= 16.0);
    assert!(r.body.dug >= 5, "worked after healing: {}", r.body.dug);
    assert!(r.body.time.unwrap() >= 23_000);
}

#[test]
fn a_torch_in_the_bag_makes_the_shelter_one_cell_bigger_and_is_placed() {
    // hill
    let mut r = run(hill, 11_700, 5);
    r.body.inv.add("torch", 2, None);
    r.mind_night().unwrap();
    // the shelter takes a torch; the night's digging lights its tunnel with the other one
    assert!(r.body.count("torch") <= 1, "a torch stands in the hill: {} left", r.body.count("torch"));
    // flat ground: a hut of two cells
    let mut r = run(lava_below, 12_100, 30);
    r.body.inv.add("torch", 2, None);
    r.mind_night().unwrap();
    assert_eq!(r.body.count("torch"), 1, "a torch stands in the hut");
    assert_eq!(r.body.get(BlockPos::new(1, 66, 0)), "cobblestone");
    assert_eq!(r.body.get(BlockPos::new(2, 64, 0)), "air", "door opened at dawn");
}

/// A bed of any colour carried, the overworld set, and cobblestone for a hut if needed.
fn bed_run(terrain: fn(BlockPos) -> &'static str, time: i64, dim: Option<crate::survival::nether::dimension::Dim>) -> Run<Mock> {
    let mut r = run(terrain, time, 20);
    r.body.inv.add("white_bed", 1, None);
    r.body.dim = dim;
    r
}

#[test]
#[ignore = "beds are off on the multiplayer server (early_order::BED_SLEEP)"]
fn a_bed_skips_the_night_and_no_hut_is_built() {
    use crate::survival::nether::dimension::Dim;
    let mut r = bed_run(flat, 13_000, Some(Dim::Overworld));
    r.mind_night().unwrap();
    assert_eq!(r.body.slept, 1, "lay down once");
    assert_eq!(r.body.beds_placed, 1);
    assert_eq!(r.body.woke, 0, "the server woke it at dawn");
    assert!(!super::night_bed::sleepable(r.body.time.unwrap()), "morning");
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "air", "no hut on the roof spot");
    assert_eq!(r.body.count("white_bed"), 1, "the bed is taken back");
    assert_eq!(r.body.get(BlockPos::new(1, 64, 0)), "air", "the bed is broken");
}

#[test]
fn a_bed_is_never_laid_in_the_nether_or_the_end() {
    use crate::survival::nether::dimension::Dim;
    for dim in [Dim::Nether, Dim::End, Dim::Other] {
        let mut r = bed_run(flat, 14_000, Some(dim));
        r.mind_night().unwrap();
        assert_eq!(r.body.beds_placed, 0, "{dim:?}: no bed");
        assert_eq!(r.body.slept, 0, "{dim:?}: no sleep");
    }
    // a body that does not know its dimension does not risk it either
    let mut r = bed_run(flat, 14_000, None);
    r.mind_night().unwrap();
    assert_eq!(r.body.beds_placed, 0, "unknown dimension: no bed");
}

#[test]
#[ignore = "beds are off on the multiplayer server (early_order::BED_SLEEP)"]
fn a_refused_sleep_gets_up_takes_the_bed_back_and_shelters() {
    use crate::survival::nether::dimension::Dim;
    let mut r = bed_run(lava_below, 13_000, Some(Dim::Overworld));
    r.body.refuse_sleep = true;
    r.mind_night().unwrap();
    assert_eq!(r.body.beds_placed, 1);
    assert_eq!(r.body.slept, 0);
    assert_eq!(r.body.woke, 1, "got up");
    assert_eq!(r.body.count("white_bed"), 1, "bed taken back");
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "fell back to the hut");
    assert!(r.body.time.unwrap() >= 23_000, "waited for dawn in the shelter");
}

#[test]
fn a_bed_is_not_tried_by_day_or_without_a_bed() {
    use crate::survival::nether::dimension::Dim;
    let mut r = bed_run(flat, 5_000, Some(Dim::Overworld));
    r.mind_night().unwrap();
    assert_eq!(r.body.beds_placed, 0, "day: not sleepable");
    let mut r = run(lava_below, 13_000, 20);
    r.body.dim = Some(Dim::Overworld);
    r.mind_night().unwrap();
    assert_eq!(r.body.beds_placed, 0, "no bed carried: unchanged");
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "shelter as before");
}

#[test]
#[ignore = "beds are off on the multiplayer server (early_order::BED_SLEEP)"]
fn a_bed_waits_for_the_sleepable_time_and_the_attempt_is_not_used_up_before_it() {
    use crate::survival::nether::dimension::Dim;
    let mut r = bed_run(flat, 11_500, Some(Dim::Overworld));
    r.mind_night().unwrap();
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "air", "no hut yet: the bot waits for the bed");
    assert_eq!(r.body.beds_placed, 0);
    assert_eq!(r.bed_tried, None, "the night's one attempt is still there");
    r.body.time = Some(12_600);
    r.mind_night().unwrap();
    assert_eq!(r.body.slept, 1, "tried once sleepable");
    assert_eq!(r.bed_tried, Some(0));
}

#[test]
fn monsters_close_means_no_bed_now_and_the_attempt_is_kept() {
    use crate::survival::nether::dimension::Dim;
    let mut r = bed_run(lava_below, 13_000, Some(Dim::Overworld));
    r.body.hostiles = 1;
    r.mind_night().unwrap();
    assert_eq!(r.body.beds_placed, 0, "no bed with a mob close");
    assert_eq!(r.body.slept, 0);
    assert_eq!(r.bed_tried, None, "the night's attempt is still there");
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "sheltered instead");
}

#[test]
#[ignore = "beds are off on the multiplayer server (early_order::BED_SLEEP)"]
fn a_hit_in_the_bed_gets_the_bot_up_at_once_and_it_shelters() {
    use crate::survival::nether::dimension::Dim;
    let mut r = bed_run(lava_below, 13_000, Some(Dim::Overworld));
    r.body.refuse_sleep = true;
    r.body.mob_in_bed = true;
    r.mind_night().unwrap();
    assert_eq!(r.body.woke, 1, "got up");
    assert!(r.body.woke_at.is_some_and(|t| t < 13_100), "up after the first half second, not after ten: {:?}", r.body.woke_at);
    assert_eq!(r.body.count("white_bed"), 1, "bed taken back");
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "sheltered");
}

/// Oak leaves over the bot's cell and the cell beside it, on bedrock (no stair): a hut needs both
/// roof cells cleared first, and the one over the bot is the one the floor can see.
fn canopy_bedrock(p: BlockPos) -> &'static str {
    if p.y == 66 && (p.x == 0 || p.x == 1) && p.z == 0 {
        "oak_leaves"
    } else if p.y >= 64 {
        "air"
    } else {
        "bedrock"
    }
}

#[test]
fn a_hut_under_a_canopy_clears_the_leaves_over_the_bot_first_and_is_roofed() {
    let mut r = run(canopy_bedrock, 12_100, 20);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "roof over the bot: {:?}", lines.borrow());
    assert_eq!(r.body.get(BlockPos::new(1, 66, 0)), "cobblestone", "roof beside it: {:?}", lines.borrow());
    assert!(r.body.time.unwrap() >= 23_000, "waited for dawn: {:?}", lines.borrow());
    assert_eq!(r.body.deaths, 0);
}

/// Stone one cell up beside the surface cell (the cell two above the first step's floor): the body
/// walking down onto the first step still stands at the surface's height and needs that cell.
fn ceiling_over_first_step(p: BlockPos) -> &'static str {
    if p == BlockPos::new(1, 65, 0) {
        "stone"
    } else {
        flat(p)
    }
}

/// Live R13: "the step to (8, 75, 76) ended at (8, 76, 77)": the walk onto a step at a lower level
/// is blocked by the stone two above that step, because the body is still at the higher level.
/// The stair digs that cell too, and the stair is used.
#[test]
fn a_stair_whose_first_step_is_under_a_ceiling_digs_it_and_is_used() {
    let mut r = run(ceiling_over_first_step, 12_100, 20);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(!lines.borrow().iter().any(|l| l.contains("a hut instead")), "the stair was refused: {:?}", lines.borrow());
    assert_eq!(r.body.get(BlockPos::new(3, 61, 0)), "air", "the bottom step is dug: {:?}", lines.borrow());
    assert!(r.body.time.unwrap() >= 23_000, "waited for dawn: {:?}", lines.borrow());
    assert_eq!(r.body.feet, (0, 64, 0), "back on the surface: {:?}", lines.borrow());
    assert_eq!(r.body.deaths, 0);
}

/// Live R11: the second step of the stair did not arrive, and the hut was then built from the
/// stair (not from the surface cell the night began on) and never completed. The refused step
/// backs up to the surface, and the hut goes up from there.
#[test]
fn a_stair_step_that_does_not_arrive_backs_up_to_the_surface_and_the_hut_is_built() {
    let mut r = run(flat, 12_100, 20);
    r.body.refuse_steps.push((2, 62, 0));
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(lines.borrow().iter().any(|l| l.contains("a hut instead")), "{:?}", lines.borrow());
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "the hut is roofed over the surface cell: {:?}", lines.borrow());
    assert!(r.body.time.unwrap() >= 23_000, "waited for dawn: {:?}", lines.borrow());
    assert_eq!(r.body.feet, (0, 64, 0), "back on the surface: {:?}", lines.borrow());
    assert_eq!(r.body.deaths, 0);
}

/// The shelter's own two cells (air) and the rock beside them, with water under the east step: the
/// east way is blocked (a liquid beside the step), the south way is rock.
fn water_below_the_east_step(p: BlockPos) -> &'static str {
    let shelter = (p.x == 0 || p.x == 1) && (p.y == 60 || p.y == 61) && p.z == 0;
    if p.y >= 64 || shelter {
        "air"
    } else if (p.x, p.y, p.z) == (1, 58, 0) {
        "water"
    } else {
        "stone"
    }
}

/// Live R15: the tunnel's one planned side was blocked, the tunnel was marked done, and the bot
/// stood sealed resting for most of the night (about 4 minutes with no progress). A blocked side
/// is not the end of the night's work: another side is taken.
#[test]
fn a_blocked_tunnel_side_turns_to_a_clear_one_instead_of_resting_all_night() {
    use super::night_mine::Tunnel;
    let mut m = Mock::new(water_below_the_east_step);
    m.time = Some(13_000);
    m.inv.add("wooden_pickaxe", 1, None);
    m.inv.add("cobblestone", 5, None);
    let mut r = Run::new(m, State::default());
    r.body.feet = (0, 60, 0);
    r.wanted.insert("cobblestone".into(), 16);
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let mut t = Tunnel::start(r.body.feet(), Some((1, 0)));
    let worked = r.night_round(&mut t).unwrap();
    assert!(worked, "the tunnel goes on to the south: feet {:?}, lines {:?}", r.body.feet(), lines.borrow());
    assert_ne!(r.body.feet(), (0, 60, 0), "the bot moved");
}

/// Open ground with one block overhead (two above the feet): not a cave, the night is still on.
fn one_block_overhead(p: BlockPos) -> &'static str {
    if p.x == 0 && p.z == 0 && p.y == 66 {
        "stone"
    } else {
        flat(p)
    }
}

/// A real pocket: the bot's cell walled on all four sides at feet and head height, roofed over.
fn sealed_pit(p: BlockPos) -> &'static str {
    let inside = p.x == 0 && p.z == 0 && (p.y == 64 || p.y == 65);
    let around = p.x.abs() <= 1 && p.z.abs() <= 1 && (64..=66).contains(&p.y);
    if around && !inside {
        "stone"
    } else {
        flat(p)
    }
}

#[test]
fn one_block_overhead_on_open_ground_still_takes_the_shelter() {
    // live (shelter-base hut-on-grass_5): one block over the bot ended the night policy as
    // "underground" while the bot stood on open grass; no shelter was built
    let mut r = run(one_block_overhead, 13_000, 12);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(format!("{:?}", lines.borrow()).contains("sheltering"), "{:?}", lines.borrow());
}

#[test]
fn a_real_sealed_pit_is_not_given_a_new_shelter() {
    // walls on all four sides at feet and head height and a roof: the bot is already sealed in
    let mut r = run(sealed_pit, 13_000, 12);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(!format!("{:?}", lines.borrow()).contains("sheltering"), "{:?}", lines.borrow());
    assert_eq!(r.body.count("cobblestone"), 12, "no block placed for a new shelter");
}

#[test]
fn the_cell_over_the_stair_seal_is_closed_too() {
    // live (stair-v2 trial 1): the head cell over the seal was dug so the body could cross the
    // step, and it stayed open beside the bot (a zombie reached it); it is placed from a jump
    let mut r = run(flat, 12_100, 20);
    let shelter = r.dig_stairs().unwrap();
    assert!(shelter.stairs.is_some());
    assert_ne!(r.body.get(BlockPos::new(2, 63, 0)), "air", "the cell over the seal is closed");
    assert_ne!(r.body.get(BlockPos::new(2, 62, 0)), "air", "the seal is placed");
}

/// Live R18 (2x): every night shelter was a hut (no staircase), so the night's tunnel had no
/// direction and was done at once: the bot rested sealed until dawn (about 9 game minutes, no
/// work). A tunnel from a hut digs on from inside, on a side that keeps the sealed area closed.
#[test]
fn a_hut_shelter_digs_on_from_inside_at_night_instead_of_resting() {
    use super::night_mine::Tunnel;
    // the hut's own two cells (air, feet and head) in the rock
    let hut = |p: BlockPos| if p.y >= 64 || (p.x == 0 && p.z == 0 && (p.y == 60 || p.y == 61)) { "air" } else { "stone" };
    let mut m = Mock::new(hut);
    m.time = Some(13_000);
    m.inv.add("wooden_pickaxe", 1, None);
    m.inv.add("cobblestone", 5, None);
    let mut r = Run::new(m, State::default());
    r.body.feet = (0, 60, 0);
    r.wanted.insert("cobblestone".into(), 16);
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    // the hut's tunnel: no direction (dir None)
    let mut t = Tunnel::start(r.body.feet(), None);
    let worked = r.night_round(&mut t).unwrap();
    assert!(worked, "the hut's night digs on from inside: feet {:?}, lines {:?}", r.body.feet(), lines.borrow());
    assert_ne!(r.body.feet(), (0, 60, 0), "the bot moved underground");
}

/// Live R21 (2x): the night began in the stage "craft 1 x stone_pickaxe", which was already done:
/// the tunnel planned from that stage alone (nothing to fetch) and the bot rested sealed all night.
/// The night's work is planned from the whole goal (the iron set), not from the current stage.
#[test]
fn the_night_plans_its_digging_from_the_goal_not_from_a_finished_stage() {
    use super::night_mine::Tunnel;
    let hut = |p: BlockPos| if p.y >= 64 || (p.x == 0 && p.z == 0 && (p.y == 60 || p.y == 61)) { "air" } else { "stone" };
    let mut m = Mock::new(hut);
    m.time = Some(13_000);
    m.inv.add("wooden_pickaxe", 1, None);
    m.inv.add("stone_pickaxe", 1, None);
    m.inv.add("cobblestone", 4, None);
    let mut r = Run::new(m, State::default());
    r.body.feet = (0, 60, 0);
    // the stage in progress is satisfied (the stone pickaxe is held); the goal is the iron set
    r.wanted.insert("stone_pickaxe".into(), 1);
    r.goal_wanted = crate::survival::goal::Goal::IronGear.wanted();
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let mut t = Tunnel::start(r.body.feet(), None);
    let worked = r.night_round(&mut t).unwrap();
    assert!(worked, "the goal still needs stone and ore: the bot digs: feet {:?}, lines {:?}", r.body.feet(), lines.borrow());
}

/// Live R22 (2x): the night rested sealed with 3 cobblestone (the reserve is 16) and no line: the
/// goal's plan asked for no stone, so the tunnel had nothing to dig. The cobblestone reserve is the
/// night's block reserve: while it is short, the night digs stone, whatever the goal asks.
#[test]
fn the_night_digs_stone_for_the_block_reserve_when_the_goal_asks_for_nothing() {
    use super::night_mine::Tunnel;
    let hut = |p: BlockPos| if p.y >= 64 || (p.x == 0 && p.z == 0 && (p.y == 60 || p.y == 61)) { "air" } else { "stone" };
    let mut m = Mock::new(hut);
    m.time = Some(13_000);
    m.inv.add("stone_pickaxe", 1, None);
    m.inv.add("cobblestone", 3, None);
    let mut r = Run::new(m, State::default());
    r.body.feet = (0, 60, 0);
    // nothing wanted at all (the goal's plan is empty here)
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let mut t = Tunnel::start(r.body.feet(), None);
    let worked = r.night_round(&mut t).unwrap();
    assert!(worked, "the reserve is short: the bot digs stone: feet {:?}, lines {:?}", r.body.feet(), lines.borrow());
}

/// Live R23: the bot's own hut walls (cobblestone it placed) were not in the bot's placed set, so
/// the crafted-neighbour rule counted them as people's building and refused every tunnel cell
/// beside the hut. A block the bot placed for its shelter is its own.
#[test]
fn the_shelter_walls_the_bot_places_are_its_own() {
    let mut r = run(flat, 13_000, 30);
    let lines = logs_of(&mut r);
    let shelter = r.dig_in_with(false);
    assert!(shelter.is_ok(), "a hut is built on flat ground: {:?}", lines.borrow());
    let walls: Vec<BlockPos> = [(1, 64, 0), (1, 65, 0), (-1, 64, 0), (0, 64, 1), (0, 64, -1)].iter().map(|&(x, y, z)| BlockPos::new(x, y, z)).collect();
    let placed_walls = walls.iter().filter(|w| r.body.get(**w) == "cobblestone").count();
    assert!(placed_walls >= 3, "walls are down: {placed_walls}");
    for w in walls.iter().filter(|w| r.body.get(**w) == "cobblestone") {
        assert!(r.state.placed.contains(&(w.x, w.y, w.z)), "{w:?} is the bot's own wall; recorded {:?}; lines {:?}", r.state.placed, lines.borrow());
    }
}

/// Owner's rule: at first light (23000) the sealed bot leaves once a peek shows no hostile in reach.
/// Before the change the loop only stopped at the time limit with no line; now the leave is named.
#[test]
fn at_first_light_the_sealed_bot_leaves_when_the_peek_is_clear() {
    let mut r = run(flat, 22_900, 30);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(lines.borrow().iter().any(|l| l.contains("first light")), "{:?}", lines.borrow());
    assert!(r.body.time.unwrap() < 23_000 + 300, "no wait past first light: {:?}", r.body.time);
}

/// Owner's rule: a hostile within reach at first light keeps the bot sealed (the peek is not clear).
#[test]
fn a_hostile_in_reach_at_first_light_keeps_the_bot_sealed() {
    let mut r = run(flat, 22_900, 30);
    r.body.hostiles = 1;
    let lines = logs_of(&mut r);
    let _ = r.mind_night();
    assert!(!lines.borrow().iter().any(|l| l.contains("first light: the peek is clear")), "{:?}", lines.borrow());
}

/// Owner's rule: never idle the whole night. With nothing to dig and the bot armed and fit, the
/// bot leaves after a bounded wait (IDLE_ROUNDS_LEAVE rests), not at dawn.
#[test]
fn a_night_with_no_work_is_not_spent_idle_to_dawn() {
    use crate::survival::run::care::IDLE_ROUNDS_LEAVE;
    let mut r = run(flat, 13_000, 30);
    r.body.inv.add("wooden_sword", 1, None);
    let lines = logs_of(&mut r);
    r.mind_night().unwrap();
    assert!(lines.borrow().iter().any(|l| l.contains("leaving early")), "{:?}", lines.borrow());
    let waited = r.body.time.unwrap() - 13_000;
    assert!(waited <= (IDLE_ROUNDS_LEAVE as i64 + 2) * 2000 / 50, "waited {waited} ticks, not a whole night");
}

/// Air above, water under: no staircase and no hillside can be dug here.
fn water_floor(p: BlockPos) -> &'static str {
    if p.y >= 64 {
        "air"
    } else {
        "water"
    }
}

#[test]
fn a_refused_staircase_builds_no_hut() {
    // live (stair-on-grass trial 1, wider site): the stair was refused and a hut was built on the
    // spot instead, open on two sides; a hut is not built after a refused stair (its live
    // checks failed 0 of 5), the night fails and is tried again later
    let mut r = run(water_floor, 12_100, 12);
    r.hut_ok = false;
    assert!(r.dig_in_with(true).is_err(), "no shelter here");
    assert_eq!(r.body.count("cobblestone"), 12, "no hut block placed");
}

/// Live R24 (2x): a stair shelter's tunnel was marked done when it was set, so the night's work
/// never ran in a stair: the bot sat sealed for the whole night with an empty bag (no line). A
/// stair shelter works inside like any tunnel: coal and stone are dug from its bottom.
#[test]
fn a_stair_shelter_works_inside_at_night() {
    use super::night_mine::Tunnel;
    // the stair's own cells (feet and head, here and one step east) are open air, as dug
    let hill = |p: BlockPos| if p.y >= 64 || (p.z == 0 && (p.x == 0 || p.x == 1) && (p.y == 60 || p.y == 61)) { "air" } else { "stone" };
    let mut m = Mock::new(hill);
    m.time = Some(13_000);
    m.inv.add("wooden_pickaxe", 1, None);
    let mut r = Run::new(m, State::default());
    r.body.feet = (0, 60, 0);
    r.wanted.insert("coal".into(), 4);
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let mut t = Tunnel::start(r.body.feet(), Some((1, 0)));
    t.set_trail(vec![(0, 60, 0)]);
    let worked = r.night_round(&mut t).unwrap();
    assert!(worked, "the stair shelter digs on from its bottom: feet {:?}, lines {:?}", r.body.feet(), lines.borrow());
}
