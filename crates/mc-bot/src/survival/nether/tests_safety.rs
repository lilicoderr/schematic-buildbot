//! Standing and digging rules, routes, the crossing state machine, memory and the plan.

use super::crossing::{Act, Crossing};
use super::dimension::Dim;
use super::hazard::{check_stand, safe_obsidian, safe_to_dig, Unsafe};
use super::materials::{forbidden_in_nether, readiness, trip};
use super::memory::{exit_search, Place, PortalMemory};
use super::route::route;
use super::world::synth::Synth;
use super::world::View;
use crate::survival::plan::{plan, Inventory};
use crate::world::BlockPos;
use std::collections::BTreeMap;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

struct Nothing;
impl View for Nothing {
    fn block(&self, _: BlockPos) -> Option<&'static str> {
        None
    }
    fn fluid_level(&self, _: BlockPos) -> Option<u8> {
        None
    }
}

#[test]
fn standing_rules() {
    let flat = Synth::flat("netherrack");
    assert_eq!(check_stand(&flat, (0, 64, 0)), Ok(()));
    assert_eq!(check_stand(&Nothing, (0, 64, 0)), Err(Unsafe::Unloaded));
    assert_eq!(check_stand(&flat, (0, 65, 0)), Err(Unsafe::NoFloor));
    for lava in [p(1, 63, 1), p(0, 66, 0), p(-1, 64, 0)] {
        let mut w = Synth::flat("netherrack");
        w.set(lava, "lava");
        assert_eq!(check_stand(&w, (0, 64, 0)), Err(Unsafe::Lava), "{lava:?}");
    }
    let mut cliff = Synth::flat("netherrack");
    cliff.fill((1, 1), (60, 63), (0, 0), "air");
    assert_eq!(check_stand(&cliff, (0, 64, 0)), Err(Unsafe::Ledge));
    cliff.set(p(1, 60, 0), "netherrack");
    assert_eq!(check_stand(&cliff, (0, 64, 0)), Ok(()), "a drop of three is survivable");
    let mut magma = Synth::flat("netherrack");
    magma.set(p(0, 63, 0), "magma_block");
    assert_eq!(check_stand(&magma, (0, 64, 0)), Err(Unsafe::NoFloor));
    let mut loose = Synth::flat("netherrack");
    loose.set(p(0, 63, 0), "gravel");
    loose.set(p(0, 62, 0), "air");
    assert_eq!(check_stand(&loose, (0, 64, 0)), Err(Unsafe::LooseFloor));
}

#[test]
fn digging_rules() {
    let mut w = Synth::flat("netherrack");
    w.set(p(0, 63, 0), "obsidian");
    assert!(safe_to_dig(&w, p(0, 63, 0)) && safe_obsidian(&w, p(0, 63, 0)));
    w.set(p(0, 62, 0), "lava");
    assert!(!safe_obsidian(&w, p(0, 63, 0)), "the drop would burn");
    w.set(p(5, 64, 0), "gravel");
    assert!(!safe_to_dig(&w, p(5, 63, 0)));
}

#[test]
fn routes_go_around_lava_and_never_through_it_or_a_portal() {
    let mut w = Synth::flat("netherrack");
    w.fill((4, 6), (63, 63), (-5, 5), "lava");
    let path = route(&w, (0, 64, 0), &|c| c == (10, 64, 0)).unwrap();
    for c in &path {
        assert_eq!(check_stand(&w, *c), Ok(()), "{c:?}");
    }
    assert!(path.iter().any(|c| c.2.abs() >= 7));
    w.fill((4, 6), (63, 63), (-60, 60), "lava");
    assert!(route(&w, (0, 64, 0), &|c| c == (10, 64, 0)).is_none());
    let mut gate = Synth::flat("netherrack");
    gate.set(p(2, 64, 0), "nether_portal");
    let path = route(&gate, (0, 64, 0), &|c| c == (4, 64, 0)).unwrap();
    assert!(!path.contains(&(2, 64, 0)));
    assert!(route(&gate, (0, 64, 0), &|c| c == (2, 64, 0)).is_some());
}

#[test]
fn crossing_leaves_first_then_holds_until_the_dimension_changes() {
    let mut c = Crossing::new(Dim::Nether);
    assert_eq!(c.tick(Dim::Nether, true), Act::StayOut);
    for _ in 0..20 {
        assert_eq!(c.tick(Dim::Nether, false), Act::StayOut);
    }
    assert_eq!(c.tick(Dim::Nether, false), Act::WalkIn);
    for _ in 0..90 {
        assert_eq!(c.tick(Dim::Nether, true), Act::Hold);
    }
    assert_eq!(c.tick(Dim::Overworld, false), Act::Arrived(Dim::Overworld));
}

#[test]
fn crossing_always_gives_up() {
    for pattern in [|_: u32| true, |_: u32| false, |i: u32| i > 30 && i % 2 == 0] {
        let mut c = Crossing::new(Dim::Overworld);
        let failed = (0..1000).any(|i| matches!(c.tick(Dim::Overworld, pattern(i)), Act::Fail(_)));
        assert!(failed);
    }
}

#[test]
fn portal_memory_survives_a_round_trip() {
    let a = Place { dim: Dim::Overworld, at: p(800, 64, -80) };
    let b = Place { dim: Dim::Nether, at: p(100, 70, -10) };
    let mut m = PortalMemory::default();
    m.crossed(a, b);
    m.remember(Place { dim: Dim::Nether, at: p(101, 71, -10) }, None);
    assert_eq!(m.portals.len(), 2);
    assert_eq!(m.nearest(Dim::Nether, p(0, 0, 0)).unwrap().leads_to, Some(a));
    let back = PortalMemory::from_text(&format!("{}garbage line\n", m.to_text()));
    assert_eq!(back, m);
    assert_eq!(exit_search(Dim::Overworld, p(800, 64, -81)), Some((Dim::Nether, (100, -11), 16)));
    assert_eq!(exit_search(Dim::Nether, p(100, 70, -10)), Some((Dim::Overworld, (800, -80), 128)));
}

#[test]
fn the_trip_is_the_nether_part_of_the_plan() {
    let wanted = BTreeMap::from([("quartz_block".to_string(), 4)]);
    let sp = plan(&wanted, &Inventory::default());
    let t = trip(&sp);
    assert!(t.gathers.iter().any(|g| g.item == "quartz" && g.count >= 16));
    assert!(!t.before.is_empty(), "the pickaxe is made before leaving");
    assert!(t.before.iter().all(|id| t.gathers.iter().all(|g| g.task != *id)));
    let bare = readiness(&t, &|_| 0, 0);
    assert!(bare.blockers.len() >= 4 && !bare.warnings.is_empty());
    assert!(readiness(&t, &|_| 99, 99).blockers.is_empty());
    assert!(forbidden_in_nether("red_bed") && !forbidden_in_nether("bread"));
}
