//! Cheapest way (digging and building included) to any cell satisfying a goal.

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
pub fn find(
    view: &View,
    gear: &Gear,
    start: Cell,
    goal: &dyn Fn(Cell) -> bool,
    estimate: &dyn Fn(Cell) -> u32,
    costs: &Costs,
    limits: Limits,
) -> Option<Vec<Move>> {
    let mut best: HashMap<Cell, u32> = HashMap::from([(start, 0)]);
    // per cell on the best way: (blocks swum in the current unbroken swim, whether that swim is
    // the way out of the water the bot started in, which is never capped)
    let start_wet = view(at(start)) == Some("water");
    let mut swim: HashMap<Cell, (u32, bool)> = HashMap::from([(start, (0, start_wet))]);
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
            // no planned way swims on for longer than MAX_SWIM: the cap is here, so no caller can
            // route around it (the way out of water the bot is already in stays open)
            let (run_prev, exempt_prev) = swim.get(&cell).copied().unwrap_or((0, false));
            let wet_to = view(at(to)) == Some("water");
            let (run_to, exempt_to) = match (wet_to, exempt_prev) {
                (false, _) => (0, false),
                (true, true) => (0, true),
                (true, false) => (run_prev + 1, false),
            };
            if !exempt_to && run_to > MAX_SWIM {
                continue;
            }
            let total = cost + step.cost + (costs.extra)(to);
            if best.get(&to).is_none_or(|&b| total < b) {
                best.insert(to, total);
                swim.insert(to, (run_to, exempt_to));
                came.insert(to, (cell, step));
                open.push(Reverse((total + estimate(to), total, to)));
            }
        }
    }
    None
}
