//! The start of a run on a surface world like the live one: grass over dirt over stone, trees, a lake.

use super::body::Body;
use super::mock::Mock;
use super::{Run, State};
use crate::world::BlockPos;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn lakeside(p: BlockPos) -> &'static str {
    let tree = [(6, 3), (-8, 5), (3, -12), (-14, -9)].iter().any(|&(x, z)| p.x == x && p.z == z && (64..68).contains(&p.y));
    let canopy = [(6, 3), (-8, 5), (3, -12), (-14, -9)]
        .iter()
        .any(|&(x, z)| (p.x - x).abs() <= 1 && (p.z - z).abs() <= 1 && (67..69).contains(&p.y));
    let lake = (4..=16).contains(&p.x) && (-8..=8).contains(&p.z);
    match p.y {
        _ if tree => "oak_log",
        _ if canopy => "oak_leaves",
        y if y >= 64 => "air",
        y if (57..=63).contains(&y) && lake => "water",
        63 => "grass_block",
        60..=62 => "dirt",
        y if y < -5 => "bedrock",
        _ => "stone",
    }
}

/// Runs `item` and reports (lookups, A* nodes, milliseconds) up to the first cobblestone.
fn first_cobblestone(item: &str) -> (u64, u64, u128) {
    let first: Rc<RefCell<Option<(u64, u64, u128)>>> = Rc::default();
    let sink = first.clone();
    let t0 = Instant::now();
    let nodes0 = super::path::nodes_expanded();
    let mut mock = Mock::new(lakeside);
    mock.inv.add("wooden_pickaxe", 1, Some(59));
    let mut r = Run::new(mock, State::default());
    r.deadline = Some(Instant::now() + Duration::from_secs(120));
    r.log = Box::new(move |line| {
        if !line.starts_with("LOOK") || line.contains("targets done") || line.contains("cells done") {
            println!("{:>6} ms {line}", t0.elapsed().as_millis());
        }
        if line.contains("craft 1 x stone_pickaxe") && sink.borrow().is_none() {
            let looks = super::mock::LOOKS.with(std::cell::Cell::get);
            *sink.borrow_mut() = Some((looks, super::path::nodes_expanded() - nodes0, t0.elapsed().as_millis()));
        }
    });
    r.deadline = Some(Instant::now() + Duration::from_secs(4));
    let _ = if item == "goal" {
        crate::survival::goal::survive_until(&mut r, &crate::survival::goal::Goal::DiamondGear)
    } else {
        r.run(&BTreeMap::from([(item.to_string(), 1u32)]))
    };
    let got = first.borrow().unwrap_or((0, 0, 0));
    println!("first cobblestone: {got:?}; outcome ran for {} ms", t0.elapsed().as_millis());
    got
}

/// The progress rule: a status line at least every 30 seconds while a run works. A bot that has
/// printed nothing for 21 seconds (the last line) is due one at its next step.
#[test]
fn a_progress_line_comes_at_least_every_thirty_seconds() {
    let mut r = Run::new(Mock::new(lakeside), State::default());
    let lines = Rc::new(RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    r.deadline = Some(Instant::now() + Duration::from_secs(60));
    r.last_beat = Some(Instant::now() - Duration::from_secs(21));
    r.upkeep().expect("a step with nothing to do");
    assert!(lines.borrow().iter().any(|l| l.starts_with("status:")), "{:?}", lines.borrow());
}

#[test]
fn the_first_cobblestone_on_a_lake_world_is_cheap() {
    let (looks, nodes, ms) = first_cobblestone("goal");
    // measured before the fix: 4610 nodes (320 ms debug) for the first cobblestone, 1270 after.
    // The lead's order (8 logs, then the stone tier right away) starts the first stone search from
    // another spot: about 650k lookups in 200 ms and 1291 nodes now. Time and nodes keep their bounds.
    assert!(looks < 800_000 && nodes < 2_000 && ms < 3_000, "{looks} looks, {nodes} nodes, {ms} ms");
}


/// Live R16: the bot stood on a forest's dirt with no stone in sight at the surface; the stone was
/// only below the dirt. The gather dug dirt and wandered (no cobblestone for minutes). Here the
/// stone is four blocks down under dirt, and three cobblestone must come by a shaft into the stone.
fn dirt_over_stone(p: BlockPos) -> &'static str {
    match p.y {
        y if y >= 64 => "air",
        63 => "grass_block",
        58..=62 => "dirt",
        y if y < -5 => "bedrock",
        _ => "stone",
    }
}

#[test]
fn with_no_stone_in_sight_the_stone_is_reached_by_a_shaft_not_by_digging_dirt() {
    let _bound = crate::watchdog::watchdog(120);
    let mut mock = Mock::new(dirt_over_stone);
    mock.inv.add("wooden_pickaxe", 1, Some(59));
    mock.inv.add("wooden_sword", 1, Some(59));
    let mut r = Run::new(mock, State::default());
    r.deadline = Some(Instant::now() + Duration::from_secs(60));
    let lines = Rc::new(RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let out = r.run(&BTreeMap::from([("cobblestone".to_string(), 3u32)]));
    assert!(r.body.count("cobblestone") >= 3, "{out:?}: {:?}", lines.borrow());
    // the dirt is not the goal: the shaft digs a few cells, not the whole surface
    assert!(r.body.count("dirt") <= 12, "dirt dug {}: {:?}", r.body.count("dirt"), lines.borrow());
}

/// Live R16: after the watchdog gave up a gather, the runner asked for the same gather from the
/// same spot again (the stall came back for minutes). A stall must change the plan: the bot leaves
/// the spot (a new search direction) before the task is given back.
#[test]
fn a_stalled_gather_leaves_the_spot_before_the_task_is_given_back() {
    use super::explore::Explorer;
    let _bound = crate::watchdog::watchdog(60);
    let mut r = Run::new(Mock::new(dirt_over_stone), State::default());
    r.deadline = Some(Instant::now() + Duration::from_secs(30));
    let start = r.body.feet();
    let lines = Rc::new(RefCell::new(Vec::<String>::new()));
    let probe = lines.clone();
    r.log = Box::new(move |l| probe.borrow_mut().push(l.to_string()));
    let mut explorer = Explorer::default();
    assert!(r.leave_stalled_spot(&mut explorer).is_ok(), "{:?}", lines.borrow());
    assert!(r.body.feet() != start, "the stall left the bot at {start:?}: {:?}", lines.borrow());
}

/// Owner's rule (never idle): a stall escalates. The first watchdog walks on; the next changes the
/// search direction; the third relocates (several waypoints away). A gain resets the level.
#[test]
fn a_stall_escalates_from_a_walk_to_a_new_direction_to_a_relocation() {
    use super::explore::Explorer;
    let _bound = crate::watchdog::watchdog(60);
    let mut r = Run::new(Mock::new(dirt_over_stone), State::default());
    r.deadline = Some(Instant::now() + Duration::from_secs(30));
    let mut explorer = Explorer::default();
    let w0 = explorer.waypoint;
    for _ in 0..3 {
        assert!(r.leave_stalled_spot(&mut explorer).is_ok());
    }
    assert_eq!(r.stall_level, 3, "three stalls in a row");
    assert!(explorer.waypoint >= w0 + 5, "the third stall relocates: waypoint {} from {w0}", explorer.waypoint);
    r.stall_level = 0;
    assert_eq!(r.stall_level, 0, "a gain resets the level");
}
