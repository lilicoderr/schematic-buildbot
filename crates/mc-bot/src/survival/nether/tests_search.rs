//! Lava pool and fortress search, exploration and the dry-run texts.

use super::body::NetherBody;
use super::report::{cast_plan, cast_text, portal_text, trip_text};
use super::search::{explore, find_fortress, lava_pools, waypoints, MAX_WAYPOINTS};
use super::tests_build::Fake;
use super::travel::no_guard;
use super::world::synth::Synth;
use super::world::View;
use crate::survival::act::error::fail;
use crate::survival::plan::{plan, Inventory};
use crate::world::BlockPos;
use std::collections::BTreeMap;

#[test]
fn lava_pools_count_sources_only_and_come_nearest_first() {
    let mut w = Synth::flat("netherrack");
    w.fill((20, 23), (63, 63), (0, 3), "lava");
    w.fill((-8, -7), (63, 63), (0, 2), "lava");
    for x in 0..5 {
        w.edits.insert(BlockPos::new(x, 63, 20), ("lava", 3));
    }
    let pools = lava_pools(&w, (0, 64, 0), 40, (60, 66), 4);
    let sizes: Vec<usize> = pools.iter().map(|p| p.sources.len()).collect();
    assert_eq!(sizes, vec![6, 16]);
    assert_eq!(pools[0].sources[0], BlockPos::new(-7, 63, 0));
    assert!(lava_pools(&w, (0, 64, 0), 40, (60, 66), 17).is_empty());
}

#[test]
fn a_fortress_needs_a_real_cluster_of_its_blocks() {
    let mut w = Synth::flat("netherrack");
    w.fill((10, 12), (70, 70), (0, 2), "nether_bricks");
    assert!(find_fortress(&w, (0, 64, 0), 48, (60, 80)).is_none(), "nine blocks are not a fortress");
    w.fill((30, 36), (70, 70), (0, 5), "nether_bricks");
    w.set(BlockPos::new(33, 71, 3), "spawner");
    let f = find_fortress(&w, (0, 64, 0), 48, (60, 80)).unwrap();
    assert_eq!((f.nearest.x, f.blocks, f.spawner), (30, 42, Some(BlockPos::new(33, 71, 3))));
}

#[test]
fn exploration_follows_hints_first_and_is_bounded() {
    let w = waypoints((0, 0), &[(500, 500)]);
    assert_eq!(w[0], (500, 500));
    assert_eq!(w.len(), MAX_WAYPOINTS);
    let mut body = Fake::new(Synth::flat("netherrack"), (0, 64, 0), &[]);
    let mut look = |b: &dyn super::body::NetherBody| (b.cell().0 > 60).then_some(b.cell());
    let found = explore(&mut body, &[(90, 0)], &mut look, &mut no_guard).unwrap();
    assert!(found.is_some_and(|c| c.0 > 60), "{found:?}");
    assert_eq!(body.block(BlockPos::new(0, 63, 0)), Some("netherrack"), "nothing was dug");
    let mut never = |_: &dyn super::body::NetherBody| None::<()>;
    let mut stop = |_: &mut dyn super::body::NetherBody| fail("fight first");
    assert!(explore(&mut body, &[(0, 0)], &mut never, &mut stop).is_err());
}

#[test]
fn dry_run_texts_say_what_is_needed_and_that_it_is_untested() {
    let portal = portal_text();
    assert!(portal.contains("NOT live-tested") && portal.contains("light on top of 1,0,0"), "{portal}");
    let p = cast_plan().expect("a plan");
    let short = cast_text(&p, false);
    assert_eq!(short.matches("cast obsidian").count(), 10, "{short}");
    assert!(cast_text(&p, true).lines().count() > p.steps.len());
    let wanted = BTreeMap::from([("quartz_block".to_string(), 2)]);
    let text = trip_text(&plan(&wanted, &Inventory::default()), &Inventory::default());
    assert!(text.contains("quartz") && text.contains("still needed"), "{text}");
}

#[test]
fn the_nether_search_walks_toward_a_warped_forest_clue() {
    use super::search::{seek_enders, EnderSearch};
    use crate::nav::Cell;
    let mut w = Synth::flat("netherrack");
    w.set(BlockPos::new(28, 63, 0), "warped_nylium");
    let mut body = Fake::new(w, (0, 64, 0), &[]);
    let mut state = EnderSearch::default();
    seek_enders(&mut body, &mut state).unwrap();
    assert!(body.cell().0 >= 22, "walked toward the clue, at {:?}", body.cell());
    assert_eq!(state.clue, Some((28, 63, 0)), "the clue is remembered");
    let _: Cell = body.cell();
}

#[test]
fn the_nether_search_never_enters_or_stands_beside_lava() {
    use super::search::{seek_enders, EnderSearch};
    let mut w = Synth::flat("netherrack");
    w.fill((10, 14), (63, 63), (-3, 3), "lava");
    w.set(BlockPos::new(28, 63, 0), "warped_nylium");
    let mut body = Fake::new(w, (0, 64, 0), &[]);
    seek_enders(&mut body, &mut EnderSearch::default()).unwrap();
    assert!(!body.trail.is_empty());
    for c in &body.trail {
        assert_ne!(body.world.block(BlockPos::new(c.0, c.1, c.2)), Some("lava"), "stepped in lava at {c:?}");
        assert_ne!(body.world.block(BlockPos::new(c.0, c.1 - 1, c.2)), Some("lava"), "stood over lava at {c:?}");
    }
    assert!(body.cell().0 >= 22, "went around the lake, at {:?}", body.cell());
}

#[test]
fn an_enderman_in_sight_stops_the_nether_walk_before_it_starts() {
    use super::search::{seek_enders, EnderSearch, ENDERMAN_ID};
    let mut w = Synth::flat("netherrack");
    w.set(BlockPos::new(28, 63, 0), "warped_nylium");
    let mut body = Fake::new(w, (0, 64, 0), &[]);
    body.mobs = vec![(ENDERMAN_ID, 20.0)];
    assert!(seek_enders(&mut body, &mut EnderSearch::default()).is_ok());
    assert!(body.trail.is_empty(), "stopped at once, the hunt looks again");
    assert_eq!(body.cell(), (0, 64, 0));
}
