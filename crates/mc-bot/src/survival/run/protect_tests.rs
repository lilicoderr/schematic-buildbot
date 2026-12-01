//! What may be dug next to what: stone-like blocks never protect, the bot's own blocks are always
//! diggable, and somebody else's crafted blocks protect (see `safety::safe_to_dig`).

use super::protect::Rules;
use super::safety::safe_to_dig;
use crate::world::BlockPos;
use std::collections::HashSet;

/// A stone world with one wall of `wall` at x = 1 (nine cells, the target's east face).
fn walled(wall: &'static str) -> impl Fn(BlockPos) -> Option<&'static str> {
    move |q: BlockPos| Some(if q.x == 1 && (63..=65).contains(&q.y) && (-1..=1).contains(&q.z) { wall } else { "stone" })
}

#[test]
fn a_cobblestone_wall_next_to_the_dig_is_dug_like_any_stone() {
    // people's cobblestone is not a sign of people: the target is ordinary stone
    let view = walled("cobblestone");
    assert!(safe_to_dig(&view, &Rules::default(), BlockPos::new(0, 64, 0)));
}

#[test]
fn a_plank_wall_somebody_else_built_still_protects_the_dig() {
    let view = walled("oak_planks");
    assert!(!safe_to_dig(&view, &Rules::default(), BlockPos::new(0, 64, 0)));
}

#[test]
fn a_plank_wall_the_bot_placed_itself_is_dug() {
    let view = walled("oak_planks");
    let own: HashSet<BlockPos> = (63..=65).flat_map(|y| (-1..=1).map(move |z| BlockPos::new(1, y, z))).collect();
    let rules = Rules { own, ..Rules::default() };
    assert!(safe_to_dig(&view, &rules, BlockPos::new(0, 64, 0)), "the bot's own planks are its own");
}

#[test]
fn a_protected_area_wins_over_own_blocks() {
    use super::protect::Area;
    let view = walled("oak_planks");
    let own: HashSet<BlockPos> = [BlockPos::new(0, 64, 0)].into_iter().collect();
    let rules = Rules { own, areas: vec![Area::new((-5, -5), (5, 5))], ..Rules::default() };
    assert!(!safe_to_dig(&view, &rules, BlockPos::new(0, 64, 0)), "--protect zones always stay");
}

#[test]
fn with_allow_gather_anywhere_somebody_elses_planks_are_dug() {
    let view = walled("oak_planks");
    let rules = Rules { anywhere: true, ..Rules::default() };
    assert!(safe_to_dig(&view, &rules, BlockPos::new(0, 64, 0)), "the flag says it may damage builds");
}
