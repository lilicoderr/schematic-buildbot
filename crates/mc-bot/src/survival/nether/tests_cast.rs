//! The whole no-diamond route on the synthetic body: plan the platform casting, carry it out
//! with lava fetched from a lake, light the portal.

use super::body::NetherBody;
use super::cast_frame::{plan_frame_cast, CastStep};
use super::frame::{inspect, Axis, Frame};
use super::refill::{refill, Fluid, SourceBook};
use super::run_frame::{cast_frame, light_cast_frame, supplies_missing};
use super::tests_build::Fake;
use super::travel::{no_guard, travel};
use super::world::synth::Synth;
use super::world::View;
use crate::survival::act::error::fail;
use crate::world::BlockPos;

fn frame() -> Frame {
    Frame { origin: BlockPos::new(0, 64, 0), axis: Axis::X, front: 1 }
}

const START: (i32, i32, i32) = (1, 64, 8);

/// Flat ground with a lava lake sunk into it, well away from the building site.
fn camp() -> Synth {
    let mut w = Synth::flat("stone");
    w.fill((15, 20), (63, 63), (-3, 4), "lava");
    w
}

fn pack() -> [(&'static str, i32); 4] {
    [("cobblestone", 640), ("bucket", 1), ("water_bucket", 1), ("flint_and_steel", 1)]
}

#[test]
fn a_frame_is_cast_in_place_and_lit_without_a_diamond_pickaxe() {
    let f = frame();
    let plan = plan_frame_cast(&camp(), &f, START).expect("a plan");
    let casts = plan.steps.iter().filter(|s| matches!(s, CastStep::Cast(_))).count();
    assert_eq!((casts, plan.lava_buckets), (10, 10));
    assert!(plan.temp_blocks <= 640, "{}", plan.temp_blocks);

    let mut body = Fake::new(camp(), START, &pack());
    let mut book = SourceBook::default();
    cast_frame(&mut body, &f, &plan, "cobblestone", &mut book, &mut no_guard).expect("cast");
    assert!(inspect(&body, &f).missing.is_empty() && inspect(&body, &f).blocked.is_empty());
    assert_eq!(book.drained.len(), 10, "one lava source per block, none used twice");
    let leftovers: Vec<_> = body.world.edits.iter().filter(|e| e.1 .0 == "cobblestone" || e.1 .0 == "water").collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    light_cast_frame(&mut body, &f).expect("light");
    assert!(inspect(&body, &f).lit);
}

#[test]
fn casting_does_not_start_without_supplies_and_a_guard_can_stop_it() {
    let f = frame();
    let plan = plan_frame_cast(&camp(), &f, START).expect("a plan");
    assert!(supplies_missing(&plan, &|_| 0, "cobblestone").len() == 3);
    let mut body = Fake::new(camp(), START, &[("cobblestone", 3)]);
    let mut book = SourceBook::default();
    assert!(cast_frame(&mut body, &f, &plan, "cobblestone", &mut book, &mut no_guard).is_err());
    assert!(body.world.edits.len() == camp().edits.len(), "nothing was touched");

    let mut body = Fake::new(camp(), START, &pack());
    let mut calls = 0;
    let mut stop = |_: &mut dyn NetherBody| {
        calls += 1;
        if calls > 5 { fail("stop asked") } else { Ok(()) }
    };
    let e = cast_frame(&mut body, &f, &plan, "cobblestone", &mut book, &mut stop).unwrap_err();
    assert!(e.to_string().contains("stop asked"), "{e}");
}

#[test]
fn a_site_next_to_lava_is_refused() {
    let mut w = camp();
    w.set(BlockPos::new(9, 63, 0), "lava");
    assert!(plan_frame_cast(&w, &frame(), START).is_err());
}

#[test]
fn drained_sources_are_never_planned_again() {
    let mut body = Fake::new(camp(), START, &[("bucket", 1)]);
    let mut book = SourceBook::default();
    refill(&mut body, &mut book, Fluid::Lava, &mut no_guard).expect("fill");
    assert_eq!((body.count("lava_bucket"), body.cell()), (1, START));
    let used = *book.drained.iter().next().unwrap();
    assert_eq!(body.block(used), Some("air"));
    // a stale view that still shows lava there does not bring it back
    body.world.set(used, "lava");
    book.note(&body, Fluid::Lava, &[used]);
    assert!(!book.known(Fluid::Lava).contains(&used));
    assert!(refill(&mut body, &mut book, Fluid::Water, &mut no_guard).is_err(), "no empty bucket");
}

#[test]
fn long_journeys_go_in_legs_around_lava_and_give_up_at_a_wall_of_it() {
    let mut w = Synth::flat("netherrack");
    w.fill((30, 33), (63, 63), (-20, 20), "lava");
    let mut body = Fake::new(w, (0, 64, 0), &[]);
    travel(&mut body, (90, 64, 0), &mut no_guard).expect("around the lake");
    assert_eq!(body.cell(), (90, 64, 0));
    let mut w = Synth::flat("netherrack");
    w.fill((30, 33), (63, 63), (-300, 300), "lava");
    let mut body = Fake::new(w, (0, 64, 0), &[]);
    assert!(travel(&mut body, (90, 64, 0), &mut no_guard).is_err());
    assert!(body.cell().0 < 29);
}

#[test]
fn a_lava_sea_with_no_way_round_is_bridged_and_the_journey_goes_on() {
    let mut w = Synth::flat("netherrack");
    w.fill((30, 59), (63, 63), (-300, 300), "lava");
    let mut body = Fake::new(w, (0, 64, 0), &[("cobblestone", 64)]);
    body.bridges = true;
    travel(&mut body, (90, 64, 0), &mut no_guard).expect("over the sea");
    assert_eq!((body.cell(), body.gap_calls), ((90, 64, 0), 1));
    assert_eq!(body.count("cobblestone"), 64 - 30);
}
