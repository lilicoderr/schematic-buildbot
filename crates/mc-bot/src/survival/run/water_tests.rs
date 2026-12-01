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
    // planks make the boat on a crafting table carried in the bag
    let (r, out, log) = go_to(
        ocean,
        |m| {
            m.inv.add("oak_planks", 5, None);
            m.inv.add("crafting_table", 1, None);
        },
        200,
    );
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
    let w = |width, around, blocks, boat| Water {
        width,
        around,
        direct: width + 6,
        blocks,
        boat,
    };
    assert_eq!(choose(&w(3, Some(10), 0, false)), Crossing::Around);
    assert_eq!(choose(&w(30, None, 0, false)), Crossing::Swim);
    assert_eq!(choose(&w(200, None, 300, false)), Crossing::Bridge);
    assert_eq!(choose(&w(200, None, 300, true)), Crossing::Boat);
    // a detour of more than twice the distance is no detour
    assert_eq!(choose(&w(20, Some(80), 0, false)), Crossing::Swim);
}

#[test]
fn water_wider_than_a_short_swim_is_not_swum_while_a_boat_or_a_way_round_exists() {
    let w = |width, around, boat| Water {
        width,
        around,
        direct: width + 6,
        blocks: 0,
        boat,
    };
    assert_eq!(choose(&w(46, None, true)), Crossing::Boat);
    assert_eq!(choose(&w(46, Some(200), false)), Crossing::Around);
    // nothing else at all: the swim is taken
    assert_eq!(choose(&w(46, None, false)), Crossing::Swim);
    assert_eq!(choose(&w(MAX_SWIM, None, false)), Crossing::Swim);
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

/// Land for x <= 0 and x >= 61; a 60 wide pool between (water y 52..=62), no way round.
fn pool(p: BlockPos) -> &'static str {
    let wet = (1..=60).contains(&p.x);
    match p.y {
        63.. => "air",
        52..=62 if wet => "water",
        _ => "stone",
    }
}

#[test]
fn a_sixty_wide_pool_is_rowed_from_the_bank_not_swum() {
    // ten blocks back from the water: the boat is launched from the bank, not from where it stands
    let mut mock = Mock::new(pool);
    mock.feet = (-10, 63, 0);
    mock.inv.add("oak_planks", 5, None);
    mock.inv.add("crafting_table", 1, None);
    let lines = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut r = Run::new(mock, State::default());
    let sink = lines.clone();
    r.log = Box::new(move |l| sink.borrow_mut().push(l.to_string()));
    let out = r.travel_to(70, 0, 1);
    let log = lines.borrow().clone();
    assert_eq!(out.map_err(|e| e.to_string()), Ok(()), "{log:?}");
    assert_eq!(r.body.rowed, 1, "{log:?}");
    assert_eq!(r.body.drowned, 0, "{log:?}");
    assert!(r.body.feet.0 >= 69, "{:?}", r.body.feet);
}

#[test]
fn a_bot_already_in_the_water_is_not_frozen_by_the_crossing_choice() {
    let mut mock = Mock::new(pool);
    mock.feet = (30, 61, 0);
    mock.inv.add("oak_planks", 5, None);
    mock.inv.add("crafting_table", 1, None);
    let mut r = Run::new(mock, State::default());
    let out = r.travel_to(70, 0, 1);
    assert_eq!(out.map_err(|e| e.to_string()), Ok(()));
    assert!(r.body.feet.0 >= 69, "{:?}", r.body.feet);
    assert_eq!(r.body.rowed, 0, "a swimmer does not stop to launch a boat");
}
