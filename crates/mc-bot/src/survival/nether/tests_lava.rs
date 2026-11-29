//! Casting, scooping, bridging and gathering on the synthetic body.

use super::body::NetherBody;
use super::bridge::{blocks_needed, plan_bridge, protected, BLOCKS_PER_STEP};
use super::hazard::safe_stand;
use super::lava::{lava_reach, plan_cast, plan_scoop, SPREAD_NETHER, SPREAD_OVERWORLD};
use super::run;
use super::tests_build::Fake;
use super::world::synth::Synth;
use super::world::View;
use crate::world::{BlockPos, Face};

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

#[test]
fn flowing_lava_reach_is_bounded_by_walls_and_distance() {
    let mut w = Synth::flat("stone");
    let open = lava_reach(&w, &[p(0, 64, 0)], SPREAD_OVERWORLD);
    assert!(open.contains(&p(3, 64, 0)) && !open.contains(&p(4, 64, 0)) && !open.contains(&p(0, 65, 0)));
    assert!(lava_reach(&w, &[p(0, 64, 0)], SPREAD_NETHER).contains(&p(7, 64, 0)));
    w.set(p(0, 63, 0), "air");
    assert_eq!(lava_reach(&w, &[p(0, 63, 0)], SPREAD_OVERWORLD).len(), 1, "a closed pit holds it");
}

#[test]
fn a_cast_in_a_pit_makes_obsidian_and_takes_the_water_back() {
    let mut w = Synth::flat("stone");
    let target = p(0, 63, 0);
    w.set(target, "air");
    let plan = plan_cast(&w, target).unwrap();
    assert_eq!(plan.mould.len(), 1, "the ground is the mould; only the backstop is added");
    assert!(plan.stand.1 > target.y);
    assert!((plan.stand.0 - target.x).abs() + (plan.stand.2 - target.z).abs() >= 2);
    let items = [("lava_bucket", 1), ("water_bucket", 1), ("cobblestone", 4)];
    let mut body = Fake::new(w, plan.stand, &items);
    run::cast(&mut body, &plan, "cobblestone", SPREAD_OVERWORLD).unwrap();
    assert_eq!(body.block(target), Some("obsidian"));
    assert_eq!((body.count("water_bucket"), body.count("bucket")), (1, 1));
    assert_eq!(body.block(p(0, 64, 0)), Some("air"));
}

#[test]
fn a_cast_is_refused_next_to_water_or_without_buckets() {
    let mut w = Synth::flat("stone");
    w.set(p(0, 63, 0), "air");
    let plan = plan_cast(&w, p(0, 63, 0)).unwrap();
    let mut body = Fake::new(w, plan.stand, &[("water_bucket", 1)]);
    assert!(run::cast(&mut body, &plan, "cobblestone", SPREAD_OVERWORLD).is_err());
    body.world.set(p(1, 63, 0), "water");
    assert!(plan_cast(&body.world, p(0, 63, 0)).is_err());
}

#[test]
fn lava_is_scooped_from_a_distance_and_only_from_a_source() {
    let mut w = Synth::flat("stone");
    w.fill((5, 8), (63, 63), (-2, 2), "lava");
    let lake: Vec<BlockPos> = w.edits.keys().copied().collect();
    let s = plan_scoop(&w, &lake, SPREAD_OVERWORLD).unwrap();
    assert!(safe_stand(&w, s.stand));
    let near = lake.iter().map(|l| (l.x - s.stand.0).abs().max((l.z - s.stand.2).abs())).min().unwrap();
    assert!(near >= 2, "{:?}", s.stand);
    let mut body = Fake::new(w, s.stand, &[("bucket", 1)]);
    run::scoop(&mut body, &s, "lava").unwrap();
    assert_eq!(body.count("lava_bucket"), 1);
    let mut flowing = Synth::flat("stone");
    flowing.edits.insert(p(5, 63, 0), ("lava", 2));
    assert!(plan_scoop(&flowing, &[p(5, 63, 0)], SPREAD_OVERWORLD).is_none());
}

fn ravine() -> Synth {
    let mut w = Synth::flat("netherrack");
    w.fill((3, 8), (62, 63), (-9, 9), "air");
    w.fill((3, 8), (56, 61), (-9, 9), "lava");
    w
}

#[test]
fn a_bridge_over_lava_has_curbs_and_rails_before_every_step() {
    let plan = plan_bridge(&ravine(), (2, 64, 0), Face::East, 7).unwrap();
    assert!(blocks_needed(&plan) <= 7 * BLOCKS_PER_STEP + 2);
    let mut body = Fake::new(ravine(), (1, 64, 0), &[("cobblestone", 64)]);
    run::bridge(&mut body, &plan, Face::East, "cobblestone").unwrap();
    assert!(!body.sneaking);
    assert_eq!(body.cell(), (9, 64, 0));
    for x in 3..=9 {
        assert!(protected(&body, (x, 64, 0), Face::East), "x = {x}");
    }
}

#[test]
fn a_bridge_is_refused_level_with_lava_too_long_or_without_blocks() {
    let mut level = ravine();
    level.fill((3, 8), (62, 63), (-9, 9), "lava");
    assert!(plan_bridge(&level, (2, 64, 0), Face::East, 7).is_err());
    assert!(plan_bridge(&ravine(), (2, 64, 0), Face::East, 33).is_err());
    let plan = plan_bridge(&ravine(), (2, 64, 0), Face::East, 7).unwrap();
    let mut poor = Fake::new(ravine(), (2, 64, 0), &[("cobblestone", 5)]);
    assert!(run::bridge(&mut poor, &plan, Face::East, "cobblestone").is_err());
    assert_eq!(poor.count("cobblestone"), 5, "nothing placed");
}

#[test]
fn gathering_leaves_ore_that_holds_back_lava() {
    let mut w = Synth::flat("netherrack");
    w.set(p(3, 64, 0), "nether_quartz_ore");
    w.set(p(-8, 64, 0), "nether_quartz_ore");
    w.set(p(-9, 64, 0), "lava");
    let mut body = Fake::new(w, (0, 64, 0), &[]);
    assert_eq!(run::gather(&mut body, &["nether_quartz_ore"], "quartz", 1).unwrap(), 1);
    assert!(run::gather(&mut body, &["nether_quartz_ore"], "quartz", 1).is_err());
    assert_eq!(body.block(p(-8, 64, 0)), Some("nether_quartz_ore"));
    // next to somebody's work: never taken
    body.world.set(p(0, 64, 4), "nether_quartz_ore");
    body.world.set(p(1, 64, 4), "cobblestone");
    assert!(run::gather(&mut body, &["nether_quartz_ore"], "quartz", 1).is_err());
}
