//! Cheapest way (digging and building included) to any cell satisfying a goal.

use super::moves::{moves, Gear, Move};
use super::safety::View;
use crate::nav::Cell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub nodes: usize,
    /// Horizontal distance from the start the search may go.
    pub radius: i32,
    /// Wall-clock time one search may take: past it the search gives up (no way this time), so a
    /// slow search cannot hold the bot silent for long.
    pub time: Duration,
}

pub const NEAR: Limits = Limits { nodes: 30_000, radius: 48, time: Duration::from_secs(5) };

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
    let mut came: HashMap<Cell, (Cell, Move)> = HashMap::new();
    let mut open = BinaryHeap::from([Reverse((estimate(start), 0u32, start))]);
    let mut expanded = 0;
    let stop = Instant::now() + limits.time;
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
        if expanded > limits.nodes || (expanded % 256 == 0 && Instant::now() >= stop) {
            return None;
        }
        for step in moves(view, gear, cell) {
            let to = step.to;
            if (to.0 - start.0).abs() > limits.radius || (to.2 - start.2).abs() > limits.radius || costs.banned.contains(&to) {
                continue;
            }
            let total = cost + step.cost + (costs.extra)(to);
            if best.get(&to).is_none_or(|&b| total < b) {
                best.insert(to, total);
                came.insert(to, (cell, step));
                open.push(Reverse((total + estimate(to), total, to)));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::BlockPos;

    /// An open plain of stone with air above and a goal that is never reached: only the time cap
    /// (or the node cap) can end the search.
    #[test]
    fn a_search_gives_up_at_its_time_cap() {
        let view = |p: BlockPos| Some(if p.y <= 63 { "stone" } else { "air" });
        let never = |_: Cell| false;
        let zero = |_: Cell| 0u32;
        let banned = HashSet::new();
        let limits = Limits { nodes: 50_000_000, radius: 100_000, time: Duration::from_millis(200) };
        let t0 = Instant::now();
        let out = find(&view, &Gear::default(), (0, 64, 0), &never, &zero, &Costs { banned: &banned, extra: &zero }, limits);
        assert!(out.is_none());
        assert!(t0.elapsed() < Duration::from_secs(3), "the search ran {:?} past its 200 ms cap", t0.elapsed());
    }
}
