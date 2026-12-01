//! The start of a run on a surface world like the live one: grass over dirt over stone, trees, a lake.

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

