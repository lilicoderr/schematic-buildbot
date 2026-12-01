//! Nether safety while travelling, on the synthetic body: threat looks between walk stretches,
//! soul sand by lava, no digging into lava pockets, piglins and wither skeletons.

use super::body::NetherBody;
use super::hazard::{check_stand, Unsafe};
use super::run::{gather, mine};
use super::safety::{PIGLIN, WITHER_SKELETON};
use super::tests_build::Fake;
use super::travel::{no_guard, travel, WATCH_EVERY};
use super::world::synth::Synth;
use super::world::View;
use crate::world::BlockPos;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

/// Soul sand (slow) and magma (burns) are no floor at all, so no route crosses them, lava near
/// or not; the standing rules are the rail the journey keeps.
#[test]
fn soul_sand_and_magma_are_never_stood_on() {
    for floor in ["soul_sand", "magma_block"] {
        let mut w = Synth::flat("netherrack");
        w.set(p(0, 63, 0), floor);
        assert_eq!(check_stand(&w, (0, 64, 0)), Err(Unsafe::NoFloor), "{floor}");
        w.set(p(3, 63, 0), "lava");
        assert!(check_stand(&w, (0, 64, 0)).is_err(), "{floor} by lava");
    }
}
#[test]
fn a_journey_looks_for_threats_between_short_stretches() {
    let mut body = Fake::new(Synth::flat("netherrack"), (0, 64, 0), &[]);
    travel(&mut body, (30, 64, 0), &mut no_guard).expect("walk");
    assert_eq!(body.cell(), (30, 64, 0));
    assert!(
        body.looks as usize >= 30 / WATCH_EVERY,
        "{} looks",
        body.looks
    );
}

#[test]
fn a_sidestep_to_dodge_a_fireball_is_followed_by_a_new_plan() {
    let mut body = Fake::new(Synth::flat("netherrack"), (0, 64, 0), &[]);
    body.dodge_once = Some((0, 2));
    travel(&mut body, (30, 64, 0), &mut no_guard).expect("walk");
    assert_eq!(body.cell(), (30, 64, 0));
}

#[test]
fn digging_never_opens_a_lava_pocket() {
    let lava = || {
        let mut w = Synth::flat("netherrack");
        w.set(p(2, 63, 0), "lava");
        w
    };
    // the blocks beside and above the lava: all six neighbours are checked
    assert!(mine(&mut Fake::new(lava(), (0, 64, 0), &[]), p(2, 64, 0)).is_err());
    assert!(mine(&mut Fake::new(lava(), (0, 64, 0), &[]), p(3, 63, 0)).is_err());
    let mut above = Synth::flat("netherrack");
    above.set(p(4, 65, 0), "lava");
    above.set(p(4, 64, 0), "netherrack");
    assert!(mine(&mut Fake::new(above, (0, 64, 0), &[]), p(4, 64, 0)).is_err());
}

#[test]
fn nothing_is_gathered_in_sight_of_piglins_without_gold_armor() {
    let mut w = Synth::flat("netherrack");
    w.set(p(3, 64, 0), "quartz");
    let mut body = Fake::new(w, (0, 64, 0), &[]);
    body.mobs = vec![(PIGLIN, 9.0)];
    assert!(gather(&mut body, &["quartz"], "quartz", 1).is_err());
    assert_eq!(body.block(p(3, 64, 0)), Some("quartz"));
}

/// A lake 130 blocks wide along the line to the goal, with dry shore on both ends and no way round.
fn wide_lake() -> Synth {
    let mut w = Synth::flat("netherrack");
    w.fill((30, 159), (63, 63), (-300, 300), "water");
    w
}

#[test]
fn a_lake_too_wide_to_bridge_is_rowed_over_and_the_journey_goes_on() {
    let mut body = Fake::new(wide_lake(), (0, 64, 0), &[]);
    body.boat = true;
    travel(&mut body, (200, 64, 0), &mut no_guard).expect("over the lake");
    assert_eq!(body.cell(), (200, 64, 0));
}

#[test]
fn without_a_boat_a_wide_lake_still_ends_the_journey_on_the_shore() {
    let mut body = Fake::new(wide_lake(), (0, 64, 0), &[]);
    assert!(travel(&mut body, (200, 64, 0), &mut no_guard).is_err());
    assert!(body.cell().0 < 30, "{:?}", body.cell());
}

#[test]
fn a_wither_skeleton_is_not_a_reason_to_stop_a_journey_without_a_bridge() {
    // the rule itself is tested in safety.rs; a plain walk with one in sight still goes on
    let mut body = Fake::new(Synth::flat("netherrack"), (0, 64, 0), &[]);
    body.mobs = vec![(WITHER_SKELETON, 8.0)];
    travel(&mut body, (12, 64, 0), &mut no_guard).expect("walk");
}
