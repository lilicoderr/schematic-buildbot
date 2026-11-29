//! What the heuristics cannot protect (docs/SURVIVAL.md, "Residual risk"). These pin the limit
//! down: only `--protect` keeps such a build safe.

use super::protect::{Area, Rules};
use super::safety::safe_to_dig;
use crate::world::BlockPos;

/// A dirt hut wall on grass, with nothing crafted anywhere near it.
fn hut(p: BlockPos) -> Option<&'static str> {
    let wall = p.x == 3 && (64..67).contains(&p.y);
    Some(if wall || p.y < 63 { "dirt" } else if p.y == 63 { "grass_block" } else { "air" })
}

#[test]
fn a_plain_dirt_build_is_only_safe_inside_a_protected_area() {
    let wall = BlockPos::new(3, 65, 0);
    assert!(safe_to_dig(&hut, &Rules::default(), wall), "known limit: it looks like terrain");
    let rules = Rules { areas: vec![Area::new((2, -2), (4, 2))], ..Rules::default() };
    assert!(!safe_to_dig(&hut, &rules, wall));
}
