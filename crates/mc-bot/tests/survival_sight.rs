//! Survival plans never break a block they cannot see: planned that way, and held to it by the
//! strict simulator. Creative plans are measured against the same rule, for the record.

use mc_bot::plan::{Plan, Step};
use mc_bot::schematic::Schematic;
use mc_bot::sim::{self, World, SIGHT_STAT};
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

fn seconds(plan: &Plan) -> f64 {
    mc_bot::multi::est_seconds(plan)
}

#[test]
fn survival_plans_are_complete_and_pass_the_strict_simulator() {
    let _bound = watchdog(600);
    for name in NAMES {
        let schem = shipped(name);
        let plan = slice::slice_survival(&schem, ORIGIN, 767).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(plan.header.unreachable.is_empty(), "{name}: left out {:?}", plan.header.unreachable);
        assert!(plan.header.stats.iter().any(|(k, _)| k == SIGHT_STAT), "{name}");
        sim::simulate(&plan, &schem).unwrap_or_else(|e| panic!("{name}: step {}: {}", e.step + 1, e.msg));
        let (breaks, hidden) = unseen(&plan);
        assert_eq!(hidden, 0, "{name}: {hidden} of {breaks}");
        // the mark survives the text form, so a saved plan is held to the rule as well
        let again = mc_bot::plan_parse::parse(&plan.to_text()).unwrap();
        assert!(again.header.stats.iter().any(|(k, _)| k == SIGHT_STAT), "{name}");
        let creative = slice::slice(&schem, ORIGIN, 767).unwrap();
        let (old_breaks, old_hidden) = unseen(&creative);
        println!(
            "{name}: survival {breaks} breaks, 0 unseen, {:.0} s; creative {old_breaks} breaks, {old_hidden} unseen, {:.0} s",
            seconds(&plan),
            seconds(&creative)
        );
    }
}

/// The strict simulator really rejects: a creative plan with a hidden break fails once marked.
#[test]
fn a_marked_plan_with_a_hidden_break_is_rejected() {
    let _bound = watchdog(300);
    let schem = shipped("factory-small.schem");
    let mut plan = slice::slice(&schem, ORIGIN, 767).unwrap();
    assert!(unseen(&plan).1 > 0, "the creative plan was expected to have unseen breaks");
    sim::simulate(&plan, &schem).unwrap();
    plan.header.stats.push((SIGHT_STAT.into(), "every_break".into()));
    let error = sim::simulate(&plan, &schem).unwrap_err();
    assert!(error.msg.contains("out of sight"), "{}", error.msg);
}
