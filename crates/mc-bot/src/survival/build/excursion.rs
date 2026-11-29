//! Where in a plan the bot can still get supplies. Up on the structure there is often no way
//! to the ground and back (a two block drop cannot be climbed), so it has to fill up before it
//! leaves. This replays the plan offline and marks the steps with a round trip to the ground.

use crate::nav::{cell_feet, Cell, Terrain};
use crate::plan::{Plan, Step};
use crate::schematic::split_state;
use crate::sim::{self, World};
use crate::sim_rules::full_top;
use crate::survival::act::terrain::{is_passable, visible_face, RADIUS};
use crate::survival::act::walk::{eye_of, SURVIVAL_REACH};
use crate::world::{eye_to_box, BlockPos, CLICK_REACH};
use std::collections::HashSet;

/// The live search for a spot to see a block from ([`super::supply::round_trip`]).
const SPOT_RADIUS: i32 = RADIUS - 1;
const SPOT_NODES: usize = 20_000;

/// How far (horizontally) and how long the way to the chests is searched, offline here and live
/// in [`super::supply`]: the two must agree. factory-small alone is about 50 blocks long.
pub const SUPPLY_RADIUS: i32 = 96;
pub const SUPPLY_NODES: usize = 60_000;

/// Whether step `st` takes items from the inventory.
pub fn takes_items(st: &Step) -> bool {
    matches!(st, Step::Place { .. } | Step::Support { .. } | Step::Pillar(_))
}

/// `safe[i]`: step `i` takes items, and just before it the bot can walk to the plan's start
/// (on the ground, outside the build) and back again.
pub fn safe_steps(plan: &Plan) -> Vec<bool> {
    safe_steps_within(plan, SUPPLY_RADIUS - 1, SUPPLY_NODES)
}

fn safe_steps_within(plan: &Plan, radius: i32, nodes: usize) -> Vec<bool> {
    let start = plan.header.start;
    let walkable = |t: &Terrain, a: Cell, b: Cell| a == b || t.route(a, &|c| c == b, radius, nodes).is_some();
    let mut safe = vec![false; plan.steps.len()];
    replay(plan, &mut |i, st, world, terrain| {
        if takes_items(st) {
            safe[i] = walkable(terrain, world.feet, start) && walkable(terrain, start, world.feet);
        }
    });
    safe
}

/// The `Break` steps whose block the bot could not see: not from where the plan has it, and not
/// from any cell it can walk to and back. The live executor stops at such a step.
pub fn hidden_breaks(plan: &Plan) -> Vec<(usize, BlockPos)> {
    let mut hidden = Vec::new();
    replay(plan, &mut |i, st, world, terrain| {
        let Step::Break(at) = *st else { return };
        let solid = |p: BlockPos| {
            let c = (p.x, p.y, p.z);
            p.y < world.ground_y || world.blocks.get(&c).is_some_and(|s| !is_passable(&split_state(s).0))
        };
        let sees = |c: Cell, reach: f64| {
            let feet = cell_feet(c);
            eye_to_box(feet, at) <= reach && visible_face(&solid, eye_of(feet), at).is_some()
        };
        let home = world.feet;
        if sees(home, CLICK_REACH) {
            return;
        }
        let goal = |c: Cell| (c == home || terrain.can_stand(c)) && (c.0, c.2) != (at.x, at.z) && sees(c, SURVIVAL_REACH);
        let spot = terrain.route(home, &goal, SPOT_RADIUS, SPOT_NODES).and_then(|way| way.last().copied());
        if spot.is_none_or(|s| terrain.route(s, &|c| c == home, SPOT_RADIUS, SPOT_NODES).is_none()) {
            hidden.push((i, at));
        }
    });
    hidden
}

/// Run the plan offline, calling `visit` before each step with the world and walking terrain.
fn replay(plan: &Plan, visit: &mut dyn FnMut(usize, &Step, &World, &Terrain)) {
    let mut world = World::new(plan.header.origin.1, plan.header.start);
    let mut terrain = Terrain::new(plan.header.origin.1, HashSet::new());
    for (i, st) in plan.steps.iter().enumerate() {
        visit(i, st, &world, &terrain);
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

    fn shipped(name: &str) -> Plan {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../blueprints").join(name);
        let schem = crate::fetch::parse(&crate::fetch::fetch(path.to_str().unwrap()).unwrap()).unwrap();
        crate::slice::slice(&schem, (0, 64, 0), 767).unwrap()
    }

    /// The live failure at factory-small step 2329: the plan counted on restocking where the
    /// bot, searching only 39 blocks and 20000 cells, found no way to the ground.
    #[test]
    fn the_old_narrow_search_missed_places_the_factory_plan_restocks_at() {
        let plan = shipped("factory-small.schem");
        let (assumed, narrow) = (safe_steps(&plan), safe_steps_within(&plan, 39, 20_000));
        let missed: Vec<usize> = (0..plan.steps.len()).filter(|&i| assumed[i] && !narrow[i]).collect();
        println!("{} steps, {} restock places, {} of them beyond the old search, first {:?}", plan.steps.len(), assumed.iter().filter(|s| **s).count(), missed.len(), missed.first());
        assert!(!missed.is_empty());
    }

    #[test]
    fn every_planned_break_of_the_shipped_blueprints_can_be_seen() {
        for name in ["factory-small.schem", "cottage.txt", "stair-tower.txt"] {
            let plan = shipped(name);
            let hidden = hidden_breaks(&plan);
            let breaks = plan.steps.iter().filter(|s| matches!(s, Step::Break(_))).count();
            println!("{name}: {breaks} breaks, {} hidden", hidden.len());
            assert!(hidden.is_empty(), "{name}: {} of {breaks} cannot be seen, first {:?}", hidden.len(), &hidden[..hidden.len().min(8)]);
        }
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
