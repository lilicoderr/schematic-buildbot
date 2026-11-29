//! Measures a plan against what a normal player could see: breaks with no face in sight, and
//! placements that click a face the bot cannot see from where it stands.

use mc_bot::plan::{ClickStep, Plan, Step};
use mc_bot::schematic::Schematic;
use mc_bot::sim::{self, World};
use mc_bot::world::Face;
use mc_bot::{guard::Budget, sight, slice, watchdog::watchdog};
use std::time::{Duration, Instant};

const SIDES: [Face; 6] = [Face::Down, Face::Up, Face::North, Face::South, Face::West, Face::East];

#[derive(Debug, Default)]
struct Seen {
    breaks: usize,
    unseen_breaks: usize,
    places: usize,
    unseen_places: usize,
    /// Of those: clicks whose clicked cell holds nothing yet (not even the ground).
    air_places: usize,
    /// Of the unseen ones: some other neighbour shows a face towards the block from this very
    /// spot. An upper bound on what only another click would fix (the click also sets the
    /// block's direction and half).
    other_face_seen: usize,
    supports: usize,
    unseen_supports: usize,
}

/// (some click's face is out of sight, the first click is into an empty cell)
fn judge(world: &World, clicks: &[ClickStep]) -> (bool, bool) {
    let solid = |q| world.opaque(q);
    // later clicks of one step go to what the first one put there
    let Some(c) = clicks.first() else { return (false, false) };
    let there = world.solid((c.support.x, c.support.y, c.support.z));
    (!there || !sight::face_in_sight(&solid, world.feet, c.support, c.face), !there)
}

fn measure(plan: &Plan) -> Seen {
    let mut world = World::new(plan.header.origin.1, plan.header.start);
    let mut seen = Seen::default();
    for step in &plan.steps {
        match step {
            Step::Break(p) => {
                seen.breaks += 1;
                seen.unseen_breaks += usize::from(!sight::in_sight(&|q| world.opaque(q), world.feet, *p));
            }
            Step::Place { pos, clicks, .. } => {
                let (unseen, air) = judge(&world, clicks);
                seen.places += 1;
                seen.unseen_places += usize::from(unseen);
                seen.air_places += usize::from(air);
                let other = || SIDES.into_iter().any(|f| {
                    let n = pos.offset(f);
                    world.solid((n.x, n.y, n.z)) && sight::face_in_sight(&|q| world.opaque(q), world.feet, n, f.opposite())
                });
                seen.other_face_seen += usize::from(unseen && other());
            }
            Step::Support { clicks, .. } => {
                seen.supports += 1;
                seen.unseen_supports += usize::from(judge(&world, clicks).0);
            }
            _ => {}
        }
        sim::apply(&mut world, step).unwrap();
    }
    seen
}

fn report(name: &str, minutes: u64) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../blueprints").join(name);
    let schem: Schematic = mc_bot::fetch::parse(&mc_bot::fetch::fetch(path.to_str().unwrap()).unwrap()).unwrap();
    let started = Instant::now();
    let mut budget = Budget::new(Duration::from_secs(60 * minutes), 2048 << 20);
    let plan = slice::slice_with(&schem, (2, 64, 2), 767, &mut budget).unwrap_or_else(|e| panic!("{name}: {e}"));
    let took = started.elapsed().as_secs();
    sim::simulate(&plan, &schem).unwrap_or_else(|e| panic!("{name}: step {}: {}", e.step + 1, e.msg));
    let moves = plan.steps.iter().filter(|s| matches!(s, Step::Move(_))).count();
    println!(
        "SIGHT {name}: planned in {took} s, estimate {:.0} s, walking {:.0} s, moves {moves}, left out {}, {:?}",
        mc_bot::multi::est_seconds(&plan),
        mc_bot::shorten::move_seconds(&plan),
        plan.header.unreachable.len(),
        measure(&plan)
    );
}

#[test]
fn what_the_small_factory_plan_does_unseen() {
    let _bound = watchdog(600);
    report("factory-small.schem", 5);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "run with --release")]
fn what_the_large_factory_plan_does_unseen() {
    let _bound = watchdog(900);
    report("factory-large.schem", 12);
}
