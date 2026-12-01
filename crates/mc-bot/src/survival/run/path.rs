//! Cheapest way (digging and building included) to any cell satisfying a goal.

use super::ground::{carries, passable};
use super::moves::{moves, Gear, Move};
use super::safety::{at, View};
use super::water::MAX_SWIM;
use crate::nav::Cell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub nodes: usize,
    /// Horizontal distance from the start the search may go.
    pub radius: i32,
    /// Wall-clock budget, when the search has one (a timed-out search finds nothing).
    pub clock: Option<Duration>,
}

pub const NEAR: Limits = Limits { nodes: 30_000, radius: 48, clock: None };
/// The search for the nearest dry ground when the bot is in water: it may have to go far, but
/// never for long (the air runs out meanwhile).
pub const WIDE: Limits = Limits { nodes: 250_000, radius: 160, clock: Some(Duration::from_millis(1500)) };
/// Blocks of the straight-line swim taken when no dry ground is known at all.
const STRAIGHT: usize = 32;

thread_local! {
    static EXPANDED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Nodes expanded by [`find`] so far on this thread (a cost measure for the tests).
pub fn nodes_expanded() -> u64 {
    EXPANDED.with(std::cell::Cell::get)
}

/// What the search will not enter (`banned`) and what each step onto a cell costs extra (`extra`,
/// e.g. the keep-away zones of the arbiter).
pub struct Costs<'a> {
    pub banned: &'a HashSet<Cell>,
    pub extra: &'a dyn Fn(Cell) -> u32,
}

/// `estimate` is a lower guess of the cost left (0 for a plain nearest-goal search).
///
/// `estimate` is a lower guess of the cost left (0 for a plain nearest-goal search).
///
/// A planned way over water swims on for at most [`MAX_SWIM`] blocks in a row, whoever asks. The
/// one exception is survival: a bot in water with no goal under that cap is taken to the nearest
/// dry standable cell (uncapped, so it is never trapped), or, when no dry ground is found in time,
/// a straight-line swim of up to [`STRAIGHT`] blocks toward the goal. The shore found is kept in
/// `gear.found` for the caller, and a shore known from earlier in the same water (`gear.shore`) is
/// tried first.
pub fn find(
    view: &View,
    gear: &Gear,
    start: Cell,
    goal: &dyn Fn(Cell) -> bool,
    estimate: &dyn Fn(Cell) -> u32,
    costs: &Costs,
    limits: Limits,
) -> Option<Vec<Move>> {
    if let Some(way) = search(view, gear, start, goal, estimate, costs, limits, true) {
        return Some(way);
    }
    if view(at(start)) != Some("water") {
        return None;
    }
    let dry = |c: Cell| {
        view(at(c)).is_some_and(|n| n != "water" && passable(n))
            && view(at((c.0, c.1 - 1, c.2))).is_some_and(carries)
    };
    if let Some(shore) = gear.shore.filter(|&s| dry(s)) {
        let near_shore = |c: Cell| ((c.0 - shore.0).abs() + (c.2 - shore.2).abs()) as u32 * 10;
        if let Some(way) = search(view, gear, start, &|c| c == shore, &near_shore, costs, WIDE, false) {
            return Some(way);
        }
    }
    if let Some(way) = search(view, gear, start, &dry, &|_| 0, costs, WIDE, false) {
        *gear.found.borrow_mut() = way.last().map(|m| m.to);
        return Some(way);
    }
    straight(view, gear, start, estimate)
}

/// A way of up to [`STRAIGHT`] swum steps, each the one that brings the estimate down most, for a
/// bot in water when no dry ground is known. Never empty when a step can be taken.
fn straight(view: &View, gear: &Gear, start: Cell, estimate: &dyn Fn(Cell) -> u32) -> Option<Vec<Move>> {
    let mut way = Vec::new();
    let mut seen = HashSet::from([start]);
    let mut cur = start;
    for _ in 0..STRAIGHT {
        let Some(next) = moves(view, gear, cur)
            .into_iter()
            .filter(|m| m.digs.is_empty() && !seen.contains(&m.to))
            .min_by_key(|m| estimate(m.to))
        else {
            break;
        };
        seen.insert(next.to);
        cur = next.to;
        way.push(next);
    }
    (!way.is_empty()).then_some(way)
}

/// The search itself; with `capped`, a swim may not run on past [`MAX_SWIM`] blocks.
#[allow(clippy::too_many_arguments)]
fn search(
    view: &View,
    gear: &Gear,
    start: Cell,
    goal: &dyn Fn(Cell) -> bool,
    estimate: &dyn Fn(Cell) -> u32,
    costs: &Costs,
    limits: Limits,
    capped: bool,
) -> Option<Vec<Move>> {
    let mut best: HashMap<Cell, u32> = HashMap::from([(start, 0)]);
    // blocks swum in a row on the best way to each cell (dry ground resets it); a bot already in
    // water carries on the count of its current swim, so a replan does not reset the cap
    let carried = if view(at(start)) == Some("water") { gear.swim_run } else { 0 };
    let mut swim: HashMap<Cell, u32> = HashMap::from([(start, carried)]);
    let mut came: HashMap<Cell, (Cell, Move)> = HashMap::new();
    let mut open = BinaryHeap::from([Reverse((estimate(start), 0u32, start))]);
    let mut expanded = 0;
    let started = Instant::now();
    while let Some(Reverse((_, cost, cell))) = open.pop() {
        if best.get(&cell).is_some_and(|&b| b < cost) {
            continue;
        }
        if goal(cell) {
            let mut path = Vec::new();
            let mut now = cell;
            while let Some((prev, step)) = came.remove(&now) {
                path.push(step);
                now = prev;
            }
            path.reverse();
            return Some(path);
        }
        expanded += 1;
        EXPANDED.with(|e| e.set(e.get() + 1));
        if expanded > limits.nodes {
            return None;
        }
        if let Some(budget) = limits.clock {
            if expanded % 256 == 0 && started.elapsed() > budget {
                return None;
            }
        }
        for step in moves(view, gear, cell) {
            let to = step.to;
            if (to.0 - start.0).abs() > limits.radius || (to.2 - start.2).abs() > limits.radius || costs.banned.contains(&to) {
                continue;
            }
            let run_prev = swim.get(&cell).copied().unwrap_or(0);
            let run_to = if view(at(to)) == Some("water") { run_prev + 1 } else { 0 };
            if capped && run_to > MAX_SWIM {
                continue;
            }
            let total = cost + step.cost + (costs.extra)(to);
            if best.get(&to).is_none_or(|&b| total < b) {
                best.insert(to, total);
                swim.insert(to, run_to);
                came.insert(to, (cell, step));
                open.push(Reverse((total + estimate(to), total, to)));
            }
        }
    }
    None
}
