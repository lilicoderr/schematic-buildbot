//! Obsidian routes: pours onto lava pools, mining, lighting checks and the route choice.

use super::frame::{Axis, Frame};
use super::lava::SPREAD_OVERWORLD;
use super::obsidian::*;
use super::world::synth::Synth;
use super::body::NetherBody;
use super::world::View;
use crate::world::BlockPos;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

/// A pool of lava sources sunk one block into stone, with a surface at y 63.
fn pool() -> (Synth, Vec<BlockPos>) {
    let mut w = Synth::flat("stone");
    w.fill((5, 8), (63, 63), (-1, 2), "lava");
    let cells = w.edits.keys().copied().collect();
    (w, cells)
}

#[test]
fn only_source_blocks_are_poured_on_and_flowing_lava_is_skipped() {
    let (mut w, cells) = pool();
    w.edits.insert(p(5, 63, 0), ("lava", 3));
    let s = lava_sources(&w, &cells);
    assert_eq!(s.len(), cells.len() - 1);
    assert!(!s.contains(&p(5, 63, 0)));
}

#[test]
fn a_pour_stands_away_from_all_lava_and_off_its_flow() {
    let (w, cells) = pool();
    let pour = plan_pour(&w, &cells, SPREAD_OVERWORLD).unwrap();
    assert_eq!(w.fluid_level(pour.source), Some(0));
    let (dx, dz) = ((pour.stand.0 - pour.source.x).abs(), (pour.stand.2 - pour.source.z).abs());
    assert!(dx.max(dz) >= 2, "never adjacent to lava");
    assert!(!cells.contains(&p(pour.stand.0, pour.stand.1 - 1, pour.stand.2)));
}

#[test]
fn many_pours_use_distinct_sources_and_stop_when_the_pool_is_used_up() {
    let (w, cells) = pool();
    let all = plan_pours(&w, &cells, SPREAD_OVERWORLD, 10);
    let mut seen: Vec<_> = all.iter().map(|x| x.source).collect();
    seen.sort_by_key(|b| (b.x, b.y, b.z));
    seen.dedup();
    assert_eq!(seen.len(), all.len());
    assert!(all.len() >= 8 && all.len() <= 10);
    assert!(plan_pours(&w, &cells[..3], SPREAD_OVERWORLD, 10).len() <= 3);
}

#[test]
fn a_pool_with_no_safe_edge_gives_no_pour() {
    let mut w = Synth::flat("stone");
    w.fill((-6, 6), (63, 63), (-6, 6), "lava");
    let cells: Vec<_> = w.edits.keys().copied().collect();
    // the standable ground is only the far rim, which the lava reach covers or cannot see
    w.floor_y = 40;
    assert!(plan_pour(&w, &cells, SPREAD_OVERWORLD).is_none());
}

#[test]
fn mining_targets_are_only_obsidian_that_drops_onto_safe_ground() {
    let mut w = Synth::flat("stone");
    w.set(p(0, 64, 0), "obsidian");
    w.set(p(4, 64, 0), "obsidian");
    w.set(p(5, 64, 0), "lava");
    assert!(mine_safe(&w, p(0, 64, 0)));
    assert!(!mine_safe(&w, p(4, 64, 0)), "lava next to it would take the drop");
    w.set(p(0, 63, 0), "lava");
    assert!(!mine_safe(&w, p(0, 64, 0)), "lava below the drop");
}

#[test]
fn lighting_is_confirmed_only_by_portal_blocks_in_the_interior() {
    let f = Frame { origin: p(0, 64, 0), axis: Axis::X, front: 1 };
    let mut w = Synth::flat("stone");
    for b in f.obsidian() {
        w.set(b, "obsidian");
    }
    assert_eq!(lit_state(&w, &f), Lit::Unlit);
    w.set(f.at(1, 1, 0), "fire");
    assert_eq!(lit_state(&w, &f), Lit::Unlit, "fire alone is not a portal");
    for b in f.interior() {
        w.set(b, "nether_portal");
    }
    assert_eq!(lit_state(&w, &f), Lit::Lit);
    w.set(f.at(0, 2, 0), "stone");
    assert_eq!(lit_state(&w, &f), Lit::Broken(1));
}

#[test]
fn flint_needs_iron_and_about_ten_gravel_without_stock() {
    assert_eq!(fire_needs(0, 0, 0), FireNeeds { iron_ingots: 1, flint: 1, gravel: 10 });
    assert_eq!(fire_needs(1, 1, 0), FireNeeds { iron_ingots: 0, flint: 0, gravel: 0 });
    assert_eq!(fire_needs(1, 0, 4).gravel, 6);
    assert!(fire_needs(0, 0, 0).gravel_is_cheap());
}

fn ctx() -> ObsidianCtx {
    ObsidianCtx { diamond_pick: false, diamonds: 0, buckets: 0, iron_ingots: 0, pool_sources: 0, pool_dist: 0, loose_obsidian: 0, obsidian_dist: 0 }
}

#[test]
fn carried_obsidian_wins_then_cheapest_route_is_chosen() {
    assert_eq!(choose_route(&ObsidianCtx { loose_obsidian: 10, ..ctx() }), Some(Route::Carry));
    // pick in hand, a big pool near: pour and mine
    let pick = ObsidianCtx { diamond_pick: true, buckets: 1, pool_sources: 12, pool_dist: 30, ..ctx() };
    assert_eq!(choose_route(&pick), Some(Route::PourAndMine));
    // no pick and no diamonds: bucket casting, needs lava sources
    let none = ObsidianCtx { buckets: 2, iron_ingots: 0, pool_sources: 12, pool_dist: 30, ..ctx() };
    assert_eq!(choose_route(&none), Some(Route::CastFrame));
    // far lava but obsidian lying around and a pick: mine it
    let ruin = ObsidianCtx { diamond_pick: true, loose_obsidian: 10, obsidian_dist: 40, pool_sources: 12, pool_dist: 400, ..ctx() };
    assert_eq!(choose_route(&ruin), Some(Route::MineExisting));
    assert_eq!(choose_route(&ctx()), None);
}

#[test]
fn a_missing_pick_is_paid_for_in_diamonds() {
    let c = ObsidianCtx { diamonds: 3, loose_obsidian: 10, obsidian_dist: 20, ..ctx() };
    assert_eq!(choose_route(&c), Some(Route::MineExisting));
    assert!(route_cost(Route::MineExisting, &ObsidianCtx { diamonds: 2, ..c }).is_none());
}

#[test]
fn the_wanted_list_follows_the_route() {
    let mine = wanted_for(Route::MineExisting);
    assert_eq!(mine.get("diamond_pickaxe"), Some(&1));
    let cast = wanted_for(Route::CastFrame);
    assert!(!cast.contains_key("diamond_pickaxe"));
    assert_eq!(cast.get("flint_and_steel"), Some(&1));
    assert_eq!(cast.get("bucket"), Some(&CAST_BUCKETS));
    assert!(!cast.contains_key("water_bucket"));
    assert_eq!(wanted_for(Route::Carry).get("obsidian"), Some(&10));
}

#[test]
fn an_iron_only_bot_from_the_cli_nether_goal_casts_the_portal() {
    use super::obsidian_run::chosen_route;
    use super::tests_build::Fake;
    use crate::survival::goal::Goal;
    // the bag the planned kit leaves: its buckets and fire, cobblestone, a lava pool, no diamond
    let kit = Goal::parse("nether").expect("the CLI's goal name").wanted();
    let bag = [
        ("bucket", kit.get("bucket").copied().unwrap_or(0) as i32),
        ("flint_and_steel", 1),
        ("cobblestone", kit.get("cobblestone").copied().unwrap_or(0) as i32),
    ];
    let (world, _) = pool();
    let body = Fake::new(world, (0, 64, 0), &bag);
    assert_eq!(chosen_route(&body), Some(Route::CastFrame));
}

#[test]
fn the_stage_builds_and_lights_a_portal_from_carried_obsidian() {
    use super::tests_build::Fake;
    let items = [("obsidian", 10), ("cobblestone", 12), ("flint_and_steel", 1)];
    let mut body = Fake::new(Synth::flat("stone"), (0, 64, 0), &items);
    super::obsidian_run::ready(&mut body).unwrap();
    assert_eq!(body.count("obsidian"), 0);
    assert!(body.find(&["nether_portal"], 1).len() == 1);
}

#[test]
fn the_stage_gives_up_with_nothing_to_work_with() {
    use super::tests_build::Fake;
    let mut body = Fake::new(Synth::flat("stone"), (0, 64, 0), &[]);
    assert!(super::obsidian_run::ready(&mut body).is_err());
}
