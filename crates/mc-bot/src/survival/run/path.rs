//! Cheapest way (digging and building included) to any cell satisfying a goal.

use super::ground::{carries, passable};
use super::moves::{moves, Gear, Move};
use super::safety::{at, View};
use super::water::MAX_SWIM;
use crate::nav::Cell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub nodes: usize,
    /// Horizontal distance from the start the search may go.
    pub radius: i32,
}

pub const NEAR: Limits = Limits { nodes: 30_000, radius: 48 };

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
/// No planned way swims on for more than [`MAX_SWIM`] blocks in a row, whoever asks. A bot that
/// stands in water and cannot reach its goal under that cap is taken to the nearest dry standable
/// cell instead (uncapped, so it is never trapped), and the caller plans again from there.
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
    search(view, gear, start, &dry, &|_| 0, costs, limits, false)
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
    // blocks swum in a row on the best way to each cell (dry ground resets it)
    let mut swim: HashMap<Cell, u32> = HashMap::from([(start, 0)]);
    let mut came: HashMap<Cell, (Cell, Move)> = HashMap::new();
    let mut open = BinaryHeap::from([Reverse((estimate(start), 0u32, start))]);
    let mut expanded = 0;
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
