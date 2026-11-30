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
    Run::new(m, State::default())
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

#[test]
fn on_flat_ground_it_walls_and_roofs_itself_in() {
    let mut r = run(flat, 12_100, 20);
    let seen = std::rc::Rc::new(std::cell::RefCell::new(0));
    let probe = seen.clone();
    r.log = Box::new(move |l| if l.contains("sheltering") { *probe.borrow_mut() += 1 });
    r.mind_night().unwrap();
    assert_eq!(*seen.borrow(), 1);
    assert!(r.body.time.unwrap() >= 23_000);
    // the roof and the three walls that are not the door stay
    assert_eq!(r.body.get(BlockPos::new(0, 66, 0)), "cobblestone");
    assert_eq!(r.body.get(BlockPos::new(-1, 64, 0)), "cobblestone");
    assert_eq!(r.body.get(BlockPos::new(0, 65, 1)), "cobblestone");
    // at dawn the door was opened again
    assert_eq!(r.body.get(BlockPos::new(1, 64, 0)), "air");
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
fn respawning_into_the_night_shelters_at_once() {
    let mut r = run(flat, 14_000, 0);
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
fn without_blocks_it_goes_on_and_does_not_retry_all_night() {
    let mut r = run(flat, 13_000, 0);
    r.mind_night().unwrap();
    assert_eq!(r.body.time, Some(13_000));
    assert_eq!(r.shelter_failed, Some(0));
}
