//! Nothing somebody built is dug, and a chest survives the loop.

use super::protect::{Area, Rules, PLAYER_LEAVES};
use super::safety::safe_to_dig;
use crate::world::BlockPos;
use std::collections::HashMap;

fn world(blocks: &[((i32, i32, i32), &'static str)]) -> impl Fn(BlockPos) -> Option<&'static str> {
    let set: HashMap<(i32, i32, i32), &'static str> = blocks.iter().copied().collect();
    move |p: BlockPos| {
        let ground = if p.y >= 64 { "air" } else if p.y == 63 { "grass_block" } else { "stone" };
        Some(set.get(&(p.x, p.y, p.z)).copied().unwrap_or(ground))
    }
}

/// A trunk at (0, 0) with a cap of `leaves`.
fn tree(leaves: &'static str) -> Vec<((i32, i32, i32), &'static str)> {
    let mut out: Vec<_> = (64..68).map(|y| ((0, y, 0), "oak_log")).collect();
    for dx in -1..=1 {
        for dz in -1..=1 {
            out.push(((dx, 68, dz), leaves));
        }
    }
    out
}

fn may(blocks: &[((i32, i32, i32), &'static str)], rules: &Rules, p: (i32, i32, i32)) -> bool {
    safe_to_dig(&world(blocks), rules, BlockPos::new(p.0, p.1, p.2))
}

#[test]
fn only_wild_trees_are_felled() {
    let none = Rules::default();
    assert!(may(&tree("oak_leaves"), &none, (0, 64, 0)));
    assert!(!may(&tree(PLAYER_LEAVES), &none, (0, 64, 0)), "placed leaves");
    assert!(!may(&[((0, 64, 0), "oak_log")], &none, (0, 64, 0)), "no leaves at all");
    // the same tree standing on stone: a pillar somebody put up
    let mut on_stone = tree("oak_leaves");
    on_stone.push(((0, 63, 0), "stone"));
    assert!(!may(&on_stone, &none, (0, 64, 0)));
    // the bot cut the bottom: what hangs above is still the tree
    let mut cut = tree("oak_leaves");
    cut.retain(|b| b.0 != (0, 64, 0));
    assert!(may(&cut, &none, (0, 65, 0)));
    // a window two blocks away
    let mut house = tree("oak_leaves");
    house.push(((2, 64, 0), "glass_pane"));
    assert!(!may(&house, &none, (0, 64, 0)));
}

#[test]
fn processed_blocks_and_their_surroundings_are_left_alone() {
    let none = Rules::default();
    for name in ["cobblestone", "oak_planks", "sandstone", "stone_bricks", "chest", "terracotta"] {
        assert!(!may(&[((0, 64, 0), name)], &none, (0, 64, 0)), "{name}");
    }
    assert!(may(&[], &none, (5, 63, 5)));
    let wall = [((7, 63, 5), "oak_planks")];
    assert!(!may(&wall, &none, (5, 63, 5)));
    assert!(may(&wall, &none, (3, 63, 5)));
}

#[test]
fn its_own_scaffold_and_the_protected_area() {
    let blocks = [((0, 64, 0), "cobblestone")];
    let mut rules = Rules::default();
    rules.own.insert(BlockPos::new(0, 64, 0));
    assert!(may(&blocks, &rules, (0, 64, 0)));
    rules.areas.push(Area::new((3, 3), (-3, -3)));
    assert!(!may(&blocks, &rules, (0, 64, 0)));
    assert!(!may(&[], &rules, (3, 63, -3)));
    assert!(may(&[], &rules, (4, 63, 0)));
    // owner's rule: a block the bot placed is its own, chests included: it is diggable
    let chest = [((9, 64, 9), "chest")];
    rules.own.insert(BlockPos::new(9, 64, 9));
    assert!(may(&chest, &rules, (9, 64, 9)));
}
