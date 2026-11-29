//! No plan breaks a block it cannot see, in either mode: planned that way, and held to it by the
//! strict simulator.

use mc_bot::plan::{Plan, Step};
use mc_bot::schematic::Schematic;
use mc_bot::sim::{self, World};
use mc_bot::world::BlockPos;
use mc_bot::{sight, slice, watchdog::watchdog};

const NAMES: [&str; 3] = ["cottage.txt", "stair-tower.txt", "factory-small.schem"];
const ORIGIN: (i32, i32, i32) = (0, 64, 0);

fn shipped(name: &str) -> Schematic {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../blueprints").join(name);
    mc_bot::fetch::parse(&mc_bot::fetch::fetch(path.to_str().unwrap()).unwrap()).unwrap()
}

/// (breaks, breaks with no face in sight from the cell the plan stands in)
fn unseen(plan: &Plan) -> (usize, usize) {
    let mut world = World::new(plan.header.origin.1, plan.header.start);
    let (mut breaks, mut hidden) = (0, 0);
    for step in &plan.steps {
        if let Step::Break(p) = step {
            breaks += 1;
            hidden += usize::from(!sight::in_sight(&|q| world.opaque(q), world.feet, *p));
        }
        sim::apply(&mut world, step).unwrap();
    }
    (breaks, hidden)
}

#[test]
fn the_shipped_plans_are_complete_and_break_nothing_unseen() {
    let _bound = watchdog(600);
    for name in NAMES {
        let schem = shipped(name);
        let plan = slice::slice(&schem, ORIGIN, 767).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(plan.header.unreachable.is_empty(), "{name}: left out {:?}", plan.header.unreachable);
        sim::simulate(&plan, &schem).unwrap_or_else(|e| panic!("{name}: step {}: {}", e.step + 1, e.msg));
        let (breaks, hidden) = unseen(&plan);
        assert_eq!(hidden, 0, "{name}: {hidden} of {breaks}");
    }
}

/// The strict simulator really rejects: a block in reach behind a wall.
#[test]
fn a_break_behind_a_wall_is_refused() {
    let mut world = World::new(64, (0, 64, 0));
    let target = BlockPos::new(3, 65, 0);
    world.blocks.insert((3, 65, 0), "cobblestone".into());
    world.scaffold.insert((3, 65, 0));
    for y in 64..68 {
        for z in -2..=2 {
            world.blocks.insert((2, y, z), "stone".into());
        }
    }
    world.sighted = true;
    let error = sim::apply(&mut world, &Step::Break(target)).unwrap_err();
    assert!(error.contains("out of sight"), "{error}");
}
