//! What the heuristics cannot protect (docs/SURVIVAL.md, "Residual risk"). These pin the limit
//! down: only `--protect` or leaving it out of `--gather-area` keeps such a build safe.

use super::protect::{Area, Rules};
use super::safety::safe_to_dig;
use crate::world::BlockPos;

/// A two high dirt wall on grass (too low to look like a wall), with nothing crafted anywhere near it.
fn hut(p: BlockPos) -> Option<&'static str> {
    let wall = p.x == 3 && (64..66).contains(&p.y);
    Some(if wall || p.y < 63 { "dirt" } else if p.y == 63 { "grass_block" } else { "air" })
}

#[test]
fn a_plain_dirt_build_is_only_safe_inside_a_protected_area() {
    let wall = BlockPos::new(3, 64, 0);
    assert!(safe_to_dig(&hut, &Rules::default(), wall), "known limit: it looks like terrain");
    let rules = Rules { areas: vec![Area::new((2, -2), (4, 2))], ..Rules::default() };
    assert!(!safe_to_dig(&hut, &rules, wall));
    let elsewhere = Rules { within: Some(vec![Area::new((10, 10), (20, 20))]), ..Rules::default() };
    assert!(!safe_to_dig(&hut, &elsewhere, wall));
}
