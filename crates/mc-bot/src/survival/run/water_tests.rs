//! Crossing water in the synthetic world: lakes, an ocean, a pond, and breath.

use super::mock::Mock;
use super::water::{choose, why_stuck, Crossing, Water, MAX_SWIM};
use super::{Run, State};
use crate::world::BlockPos;
use std::cell::RefCell;
use std::rc::Rc;

/// Land (top at y 62) for x <= 0 and x >= 31; between them a 30 wide lake, water y 52..=62 on a floor at 51.
fn lake(p: BlockPos) -> &'static str {
    let wet = (1..=30).contains(&p.x);
    match p.y {
        63.. => "air",
        52..=62 if wet => "water",
        ..=51 => "stone",
        _ => "stone",
    }
}

/// An ocean from x = 1 on, as far as anyone can see.
fn ocean(p: BlockPos) -> &'static str {
    match p.y {
        63.. => "air",
        52..=62 if p.x >= 1 => "water",
        _ => "stone",
    }
}

/// A 3 x 3 pond at x 5..=7, z -1..=1 in flat land.
fn pond(p: BlockPos) -> &'static str {
    let wet = (5..=7).contains(&p.x) && (-1..=1).contains(&p.z);
    match p.y {
        63.. => "air",
        61..=62 if wet => "water",
        _ => "stone",
    }
}

fn go_to(
    terrain: fn(BlockPos) -> &'static str,
    set: impl FnOnce(&mut Mock),
    x: i32,
) -> (Run<Mock>, Result<(), String>, Vec<String>) {
    let mut mock = Mock::new(terrain);
    mock.feet = (0, 63, 0);
    set(&mut mock);
    let lines = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut r = Run::new(mock, State::default());
    let sink = lines.clone();
    r.log = Box::new(move |l| sink.borrow_mut().push(l.to_string()));
    let out = r.travel_to(x, 0, 1).map_err(|e| e.to_string());
    let log = lines.borrow().clone();
    (r, out, log)
}

#[test]
fn a_thirty_block_lake_is_swum_without_drowning() {
    let (r, out, log) = go_to(lake, |_| {}, 36);
    assert_eq!(out, Ok(()), "{log:?}");
    assert!(r.body.feet.0 >= 35, "{:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
}

#[test]
fn a_wide_ocean_is_bridged_with_plenty_of_blocks() {
    let (r, out, log) = go_to(ocean, |m| m.inv.add("cobblestone", 300, None), 200);
    assert_eq!(out, Ok(()), "{log:?}");
    assert!(r.body.feet.0 >= 199, "{:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
    assert!(log.iter().any(|l| l.contains("Bridge")), "{log:?}");
}

#[test]
fn a_wide_ocean_is_rowed_when_there_is_wood() {
    // launched from the water itself: from the shore the boat fails (see the test below)
    let (r, out, log) = go_to(ocean, |m| {
        m.inv.add("oak_planks", 5, None);
        m.feet = (1, 62, 0);
    }, 200);
    assert_eq!(r.body.rowed, 1, "{log:?} {out:?}");
    assert_eq!(r.body.drowned, 0);
    assert!(r.body.feet.0 > 100, "{:?}", r.body.feet);
}

#[test]
fn a_small_pond_is_walked_around() {
    let (r, out, log) = go_to(pond, |_| {}, 14);
    assert_eq!(out, Ok(()), "{log:?}");
    assert!(log.iter().any(|l| l.contains("Around")), "{log:?}");
    assert_eq!(r.body.drowned, 0);
}

#[test]
fn the_choice_follows_the_time_estimate() {
    let w = |width, around, blocks, planks| Water {
        width,
        around,
        direct: width + 6,
        blocks,
        planks,
    };
    assert_eq!(choose(&w(3, Some(10), 0, 0)), Crossing::Around);
    assert_eq!(choose(&w(30, None, 0, 0)), Crossing::Swim);
    assert_eq!(choose(&w(200, None, 300, 0)), Crossing::Bridge);
    assert_eq!(choose(&w(200, None, 300, 5)), Crossing::Boat);
    // a detour of more than twice the distance is no detour
    assert_eq!(choose(&w(20, Some(80), 0, 0)), Crossing::Swim);
}

#[test]
fn a_swimmer_low_on_air_comes_up_in_time() {
    let mut mock = Mock::new(lake);
    mock.feet = (5, 55, 0);
    mock.air = 95;
    let mut r = Run::new(mock, State::default());
    r.breath.air = 95;
    r.breathe_in_time().unwrap();
    assert_eq!(r.body.feet.1, 62, "{:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
    assert_eq!(r.body.air, 300);
}

#[test]
fn a_roof_over_the_water_is_built_through_or_reported() {
    // water under a stone roof: no way up by swimming, so the loop pillars up (and fails loudly
    // at the roof instead of drowning silently)
    fn roofed(p: BlockPos) -> &'static str {
        match p.y {
            63 => "stone",
            52..=62 => "water",
            _ => "stone",
        }
    }
    let mut mock = Mock::new(roofed);
    mock.feet = (0, 60, 0);
    mock.air = 90;
    mock.inv.add("cobblestone", 10, None);
    let mut r = Run::new(mock, State::default());
    r.breath.air = 90;
    assert!(r.breathe_in_time().is_err());
}

#[test]
fn the_words_tell_water_from_unloaded_ground() {
    let wet = |p: BlockPos| Some(lake(p));
    let blind = |p: BlockPos| (p.x < 3).then(|| lake(p));
    assert!(why_stuck(&wet, (0, 63, 0), 40, 0).starts_with("water ahead"));
    assert_eq!(
        why_stuck(&blind, (0, 63, 0), 40, 0),
        "the ground ahead is not loaded"
    );
    assert_eq!(
        why_stuck(&|_| Some("stone"), (0, 63, 0), 40, 0),
        "no safe way found"
    );
}

#[test]
fn water_wider_than_the_swim_limit_is_never_swum() {
    // the 46 wide lake of the live run: 66 blocks in the bag, 3 planks: bridge, not swim
    let w = |width, around, blocks, planks| Water { width, around, direct: width + 6, blocks, planks };
    assert_eq!(choose(&w(46, None, 66, 3)), Crossing::Bridge);
    assert_eq!(choose(&w(46, None, 0, 3)), Crossing::Around, "no way across: go round, never swim");
    assert_eq!(choose(&w(46, None, 0, 5)), Crossing::Boat);
    assert_ne!(choose(&w(MAX_SWIM + 1, None, 0, 0)), Crossing::Swim);
}

#[test]
fn wide_water_is_never_swum_when_the_boat_fails() {
    // the bot stands on the shore with 5 planks: the boat cannot be launched from the land, and
    // with no blocks to bridge the 200 wide ocean must not be swum either
    let (r, out, log) = go_to(ocean, |m| m.inv.add("oak_planks", 5, None), 200);
    assert!(log.iter().any(|l| l.contains("no boat")), "{log:?}");
    assert!(r.body.feet.0 <= 0, "swum into the ocean: {:?} {log:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
    assert!(out.is_err(), "{log:?}");
}

/// Water of `wet` blocks in x on a floor at 51, dry land at top 62 on either side.
fn column(p: BlockPos, wet: bool) -> &'static str {
    match p.y {
        63.. => "air",
        52..=62 if wet => "water",
        _ => "stone",
    }
}

/// A 46 wide lake, x 1..=46.
fn lake46(p: BlockPos) -> &'static str {
    column(p, (1..=46).contains(&p.x))
}

/// An 80 wide lake, x 1..=80.
fn lake80(p: BlockPos) -> &'static str {
    column(p, (1..=80).contains(&p.x))
}

#[test]
fn a_lake_wider_than_the_swim_limit_is_seen_on_a_long_line() {
    // the 46 wide lake lies past the first 48 blocks of a 100 block line: it must still be measured
    let (r, _out, log) = go_to(lake46, |_| {}, 100);
    assert!(log.iter().any(|l| l.contains("46 wide")), "{log:?}");
    assert!(!log.iter().any(|l| l.ends_with("Swim")), "{log:?}");
    assert!(r.body.feet.0 <= 0, "swum into the lake: {:?} {log:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
}

#[test]
fn a_walk_across_wide_water_is_never_planned_as_a_swim() {
    // hunt, collect and the other plain walks go through `go`: the planner itself keeps out
    let mut mock = Mock::new(lake46);
    mock.feet = (0, 63, 0);
    let mut r = Run::new(mock, State::default());
    let out = r.go(&|_, c| c.0 >= 47, &|c| c.0.unsigned_abs() * 10);
    assert!(out.is_err(), "{:?}", r.body.feet);
    assert!(r.body.feet.0 <= 0, "{:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
}

#[test]
fn a_bot_in_the_middle_of_wide_water_swims_out_to_the_shore() {
    // 40 blocks from either shore: more than the swim limit, but the way out is never capped
    let mut mock = Mock::new(lake80);
    mock.feet = (40, 62, 0);
    let mut r = Run::new(mock, State::default());
    let out = r.go(&|_, c| c.0 <= 0, &|c| c.0.unsigned_abs() * 10);
    assert_eq!(out, Ok(()), "{:?}", r.body.feet);
    assert!(r.body.feet.0 <= 0, "{:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
}

#[test]
fn a_boat_that_keeps_failing_from_the_shore_is_given_up() {
    // no water under the boat from the shore: after the tries the crossing is dropped with a line
    let lines = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut mock = Mock::new(ocean);
    mock.feet = (0, 63, 0);
    mock.inv.add("oak_planks", 5, None);
    let mut r = Run::new(mock, State::default());
    let sink = lines.clone();
    r.log = Box::new(move |l| sink.borrow_mut().push(l.to_string()));
    for _ in 0..3 {
        r.cross_water(200, 0, 1).unwrap();
    }
    let log = lines.borrow().clone();
    assert!(log.iter().any(|l| l.contains("giving up this crossing")), "{log:?}");
    assert_eq!(r.body.rowed, 0);
}

/// A 60 wide lake, x 1..=60.
fn lake60(p: BlockPos) -> &'static str {
    column(p, (1..=60).contains(&p.x))
}

#[test]
fn a_bot_at_the_edge_of_a_wide_lake_does_not_swim_across_to_a_far_goal() {
    // standing in the first block of a 60 wide lake: the far shore is 60 swum blocks away, so the
    // planner must not swim there; it takes the bot back to the nearest dry shore instead
    let mut mock = Mock::new(lake60);
    mock.feet = (1, 62, 0);
    let mut r = Run::new(mock, State::default());
    let out = r.go(&|_, c| c.0 >= 61, &|c| c.0.unsigned_abs() * 10);
    assert!(out.is_err(), "{:?}", r.body.feet);
    assert!(r.body.feet.0 <= 0, "swum across to the far goal: {:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
}

#[test]
fn a_bot_in_the_middle_of_a_wide_lake_reaches_a_shore() {
    let mut mock = Mock::new(lake60);
    mock.feet = (30, 62, 0);
    let mut r = Run::new(mock, State::default());
    let out = r.go(&|_, c| c.0 <= 0 || c.0 >= 61, &|c| c.0.unsigned_abs().min((c.0 - 60).unsigned_abs()) * 10);
    assert_eq!(out, Ok(()), "{:?}", r.body.feet);
    assert!(r.body.feet.0 <= 0 || r.body.feet.0 >= 61, "{:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
}

/// A 200 wide lake, x 1..=200: the nearest shore of a bot at x = 100 is 100 blocks away.
fn lake200(p: BlockPos) -> &'static str {
    column(p, (1..=200).contains(&p.x))
}

#[test]
fn a_bot_far_out_in_water_still_moves_to_the_nearest_known_shore() {
    // 100 blocks from either shore: the planner must find the dry ground, not stand still
    let mut mock = Mock::new(lake200);
    mock.feet = (100, 62, 0);
    let mut r = Run::new(mock, State::default());
    let out = r.go(&|_, c| c.0 <= 0 || c.0 >= 201, &|c| c.0.unsigned_abs().min((c.0 - 200).unsigned_abs()) * 10);
    assert_eq!(out, Ok(()), "{:?}", r.body.feet);
    assert!(r.body.feet.0 <= 0 || r.body.feet.0 >= 201, "{:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
}

#[test]
fn a_bot_70_blocks_from_a_far_goal_takes_the_nearer_shore_and_does_not_freeze() {
    // in the 80 wide lake at x = 70: the west goal is 70 swum blocks away (over the cap), the east
    // shore is 11 away; the bot must end on the east shore, not stay in the water
    let mut mock = Mock::new(lake80);
    mock.feet = (70, 62, 0);
    let mut r = Run::new(mock, State::default());
    let _ = r.go(&|_, c| c.0 <= 0, &|c| c.0.unsigned_abs() * 10);
    assert!(r.body.feet.0 >= 81, "{:?}", r.body.feet);
    assert_eq!(r.body.drowned, 0);
}

/// Water without any shore, as far as anyone can see.
fn endless(p: BlockPos) -> &'static str {
    match p.y {
        63.. => "air",
        52..=62 => "water",
        _ => "stone",
    }
}

#[test]
fn a_search_for_a_shore_that_is_not_there_gives_up_in_time() {
    // no dry ground anywhere: the wide search stops at its clock and the straight swim is taken
    let mut mock = Mock::new(endless);
    mock.feet = (0, 62, 0);
    let r = Run::new(mock, State::default());
    let began = std::time::Instant::now();
    let way = r.plan_way(&|c| c.0 >= 1_000_000, &|_| 0, &std::collections::HashSet::new(), super::path::NEAR);
    assert!(began.elapsed() < std::time::Duration::from_secs(6), "{:?}", began.elapsed());
    assert!(way.is_some_and(|w| !w.is_empty()));
}

#[test]
fn the_swim_count_is_settled_when_a_walk_ends_on_land_with_an_error() {
    let mut mock = Mock::new(lake);
    mock.feet = (0, 63, 0);
    let mut r = Run::new(mock, State::default());
    r.swim_run = 20;
    let out = r.go(&|_, _| false, &|_| 0);
    assert!(out.is_err());
    assert_eq!(r.swim_run, 0);
}
