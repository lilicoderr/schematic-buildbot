//! Where in a plan the bot can still get supplies. Up on the structure there is often no way
//! to the ground and back (a two block drop cannot be climbed), so it has to fill up before it
//! leaves. This replays the plan offline and marks the steps with a round trip to the ground.

use crate::nav::{Cell, Terrain};
use crate::plan::{Plan, Step};
use crate::schematic::split_state;
use crate::sim::{self, World};
use crate::sim_rules::full_top;
use std::collections::HashSet;

const RADIUS: i32 = 160;
const NODES: usize = 60_000;

/// Whether step `st` takes items from the inventory.
pub fn takes_items(st: &Step) -> bool {
    matches!(st, Step::Place { .. } | Step::Support { .. } | Step::Pillar(_))
}

fn walkable(t: &Terrain, a: Cell, b: Cell) -> bool {
    a == b || t.route(a, &|c| c == b, RADIUS, NODES).is_some()
}

/// `safe[i]`: step `i` takes items, and just before it the bot can walk to the plan's start
/// (on the ground, outside the build) and back again.
pub fn safe_steps(plan: &Plan) -> Vec<bool> {
    let start = plan.header.start;
    let mut world = World::new(plan.header.origin.1, start);
    let mut terrain = Terrain::new(plan.header.origin.1, HashSet::new());
    let mut safe = vec![false; plan.steps.len()];
    for (i, st) in plan.steps.iter().enumerate() {
        if takes_items(st) {
            safe[i] = walkable(&terrain, world.feet, start) && walkable(&terrain, start, world.feet);
        }
        if sim::apply(&mut world, st).is_err() {
            break;
        }
        // mirror what the step changed into the walking terrain
        let changed = match st {
            Step::Pillar(c) => Some(*c),
            Step::Place { pos, .. } | Step::Support { pos, .. } | Step::Auto { pos, .. } | Step::Break(pos) => Some((pos.x, pos.y, pos.z)),
            _ => None,
        };
        if let Some(c) = changed {
            terrain.remove_block(c);
            if let Some(state) = world.blocks.get(&c) {
                let (name, props) = split_state(state);
                terrain.add_block(c, full_top(&name, &props));
            }
        }
    }
    safe
}

/// How many steps from `i` on the bot must be able to supply from its pockets: up to the first
/// safe step at least `ahead` steps later.
pub fn window(safe: &[bool], i: usize, ahead: usize) -> usize {
    let next = (i + ahead..safe.len()).find(|&j| safe[j]);
    next.unwrap_or(safe.len()) - i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematic::Schematic;

    #[test]
    fn high_pillar_work_is_marked_unreachable_from_the_ground() {
        let mut text = String::from("palette S stone\n");
        for y in 0..9 {
            text += &format!("layer {y}\nSSS\n");
        }
        let plan = crate::slice::slice(&Schematic::parse(&text).unwrap(), (0, 64, 0), 767).unwrap();
        let safe = safe_steps(&plan);
        let building: Vec<usize> = (0..plan.steps.len()).filter(|&i| takes_items(&plan.steps[i])).collect();
        assert!(safe[building[0]], "the first block is placed from the ground");
        assert!(building.iter().any(|&i| !safe[i]), "the top of the wall is built from a pillar");
    }

    #[test]
    fn the_window_reaches_the_next_place_to_restock() {
        let safe = [true, true, false, false, false, true, false];
        assert_eq!(window(&safe, 0, 1), 1);
        assert_eq!(window(&safe, 1, 1), 4);
        assert_eq!(window(&safe, 0, 3), 5);
        assert_eq!(window(&safe, 5, 1), 2);
    }
}
