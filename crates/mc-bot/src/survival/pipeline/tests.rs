//! End to end in the synthetic world: gather the whole list, bring it to the site, then spend it
//! on the plan. The build is a stand-in (the real executor needs a server): every step is applied
//! to the simulator's world, and every placement takes its item from the inventory or a chest
//! beside the site, which is what survival/build does through the protocol.

use super::*;
use crate::schematic::Schematic;
use crate::sim::{self, World};
use crate::survival::build::needs::step_items;
use crate::survival::run::mock::Mock;
use crate::survival::run::State;
use crate::watchdog::watchdog;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const SITE: Cell = (0, 64, 0);

fn flat(p: BlockPos) -> &'static str {
    match p.y {
        y if y >= 64 => "air",
        63 => "grass_block",
        58..=62 => "dirt",
        y if y < -5 => "bedrock",
        _ => "stone",
    }
}

/// Oak trees well away from the site.
fn woods(p: BlockPos) -> &'static str {
    for (x, z) in [(14, -9), (-15, 6), (6, -17)] {
        let (dx, dz) = (p.x - x, p.z - z);
        if dx == 0 && dz == 0 && (64..68).contains(&p.y) {
            return "oak_log";
        }
        if dx.abs() <= 1 && dz.abs() <= 1 && (67..69).contains(&p.y) {
            return "oak_leaves";
        }
    }
    flat(p)
}

/// A hollow tower: tall enough that the plan needs scaffold.
fn tower() -> Plan {
    let ring = "CCCC\nC..C\nC..C\nCCCC\n";
    let mut text = String::from("palette C cobblestone\npalette P oak_planks\n");
    for y in 0..9 {
        text += &format!("layer {y}\n{}", if y == 8 { ring.replace('C', "P") } else { ring.to_string() });
    }
    crate::slice::slice_survival(&Schematic::parse(&text).unwrap(), (0, 64, 0), 767).unwrap()
}

fn known(item: &str) -> bool {
    crate::version::DEFAULT.tables.item_id(item).is_some()
}

fn runner(mock: Mock) -> Run<Mock> {
    let mut run = Run::new(mock, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(150));
    run.log = Box::new(|line| println!("{line}"));
    run
}

fn ready(outcome: Provision) -> Vec<BlockPos> {
    match outcome {
        Provision::Ready { chests } => chests,
        other => panic!("not ready: {other:?}"),
    }
}

/// Take one `item` from the inventory, restocking from the supply chests when it is out.
fn spend(run: &mut Run<Mock>, chests: &[BlockPos], item: &str) {
    if run.body.count(item) == 0 {
        let chest = chests.iter().find(|c| run.body.chests.get(c).and_then(|m| m.get(item)).is_some_and(|n| *n > 0));
        let chest = *chest.unwrap_or_else(|| panic!("ran out of {item}: nothing carried or in {chests:?}"));
        assert!(run.body.withdraw(chest, item, 64).unwrap() > 0);
    }
    run.body.take(item, 1).unwrap();
}

/// The build stand-in: the whole plan is legal and the supplies last to its last step.
fn build(run: &mut Run<Mock>, plan: &Plan, job: &Job, chests: &[BlockPos]) {
    let mut world = World::new(plan.header.origin.1, plan.header.start);
    for step in &plan.steps {
        sim::apply(&mut world, step).unwrap();
        for (item, n) in step_items(step) {
            (0..n).for_each(|_| spend(run, chests, &item));
        }
        if matches!(step, crate::plan::Step::Support { .. } | crate::plan::Step::Pillar(_)) {
            spend(run, chests, &job.scaffold);
        }
    }
    assert!(world.scaffold.is_empty());
}

#[test]
fn from_an_empty_inventory_to_a_finished_tower() {
    let _bound = watchdog(170);
    let plan = tower();
    let job = Job::new(&plan, SITE, "dirt", &known).unwrap();
    assert!(job.needs.scaffold_total > 0, "the tower is meant to need scaffold");
    let mut run = runner(Mock::new(woods));
    run.body.feet = SITE;
    let chests = ready(run.provision(&job));
    assert_eq!(run.body.feet, SITE);
    // gathering never touched the building site
    let inside = |p: &BlockPos| run.rules().protected(*p);
    assert!(run.body.changed.keys().all(|p| !inside(p)), "the site was dug or built on");
    build(&mut run, &plan, &job, &chests);
}

#[test]
fn a_lost_connection_resumes_and_still_finishes() {
    let _bound = watchdog(170);
    let plan = tower();
    let job = Job::new(&plan, SITE, "dirt", &known).unwrap();
    let mut mock = Mock::new(woods);
    mock.feet = SITE;
    mock.lose_at_dig = Some(25);
    let mut first = runner(mock);
    assert!(matches!(first.provision(&job), Provision::Stopped(Outcome::Interrupted(_))));
    let state = State::parse(&first.state.to_text()).unwrap();
    let mut again = Run::new(first.body, state);
    again.deadline = Some(Instant::now() + Duration::from_secs(150));
    again.log = Box::new(|line| println!("{line}"));
    let chests = ready(again.provision(&job));
    build(&mut again, &plan, &job, &chests);
}

#[test]
fn materials_in_a_far_chest_are_hauled_in_trips_to_a_chest_by_the_site() {
    let _bound = watchdog(170);
    let plan = tower();
    let mut job = Job::new(&plan, SITE, "dirt", &known).unwrap();
    // seven stacks into an inventory of six slots (two stay free)
    job.needs.blocks = BTreeMap::from([("cobblestone".to_string(), 320)]);
    job.needs.scaffold_total = 128;
    let far = BlockPos::new(60, 64, 0);
    let stock = BTreeMap::from([("cobblestone".to_string(), 320), ("dirt".to_string(), 128), ("chest".to_string(), 1)]);
    let mut mock = Mock::new(flat);
    mock.feet = SITE;
    mock.slots = 6;
    mock.changed.insert(far, "chest");
    mock.chests.insert(far, stock.clone());
    mock.inv.add("chest", 1, None);
    let mut run = runner(mock);
    run.state.chests.push(((far.x, far.y, far.z), stock));
    let chests = ready(run.provision(&job));
    assert!(!chests.is_empty() && !chests.contains(&far), "{chests:?}");
    assert!(chests.iter().all(|c| !run.rules().protected(*c)));
    let here = run.on_site(&job);
    assert!(here["cobblestone"] >= 320 && here["dirt"] >= 128, "{here:?}");
}

#[test]
fn unobtainable_materials_are_refused_before_anything_is_dug() {
    let _bound = watchdog(60);
    let schem = Schematic::parse("palette W white_wool\nlayer 0\nWW\n").unwrap();
    let plan = crate::slice::slice_survival(&schem, (0, 64, 0), 767).unwrap();
    let job = Job::new(&plan, SITE, "dirt", &known).unwrap();
    let mut run = runner(Mock::new(woods));
    let Provision::Refused(why) = run.provision(&job) else { panic!("not refused") };
    assert!(why.iter().any(|w| w.contains("wool")), "{why:?}");
    assert_eq!(run.body.dug, 0);
}
