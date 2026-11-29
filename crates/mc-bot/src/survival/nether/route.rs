//! Bounded breadth-first routes over cells that pass [`super::hazard::check_stand`].

use super::hazard::{at, pos, safe_stand};
use super::world::{is, open, View};
use crate::nav::Cell;
use std::collections::{HashMap, VecDeque};

/// Furthest a route may wander from its start, sideways.
pub const RADIUS: i32 = 40;
pub const MAX_NODES: usize = 20_000;
/// Largest step down on a nether route (stricter than the vanilla fall limit).
const MAX_DOWN: i32 = 2;

fn in_portal(v: &dyn View, c: Cell) -> bool {
    is(v, pos(c), "nether_portal")
}

fn steps(v: &dyn View, c: Cell, goal: &dyn Fn(Cell) -> bool) -> Vec<Cell> {
    let mut out = Vec::new();
    let usable = |n: Cell| safe_stand(v, n) && (!in_portal(v, n) || goal(n));
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (x, y, z) = (c.0 + dx, c.1, c.2 + dz);
        if usable((x, y, z)) {
            out.push((x, y, z));
        } else if usable((x, y + 1, z)) && open(v, at(pos(c), 0, 2, 0)) {
            out.push((x, y + 1, z));
        } else {
            for drop in 1..=MAX_DOWN {
                let clear = (y - drop + 1..=y + 1).all(|yy| open(v, pos((x, yy, z))));
                if clear && usable((x, y - drop, z)) {
                    out.push((x, y - drop, z));
                    break;
                }
            }
        }
    }
    out
}

/// Shortest safe route (start included) to a cell satisfying `goal`. The start itself is not
/// judged (the bot is already there); every later cell must be safe. Portal cells are only
/// entered when they are the goal.
pub fn route(v: &dyn View, start: Cell, goal: &dyn Fn(Cell) -> bool) -> Option<Vec<Cell>> {
    let mut came: HashMap<Cell, Cell> = HashMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(cur) = queue.pop_front() {
        if goal(cur) {
            let mut path = vec![cur];
            let mut here = cur;
            while here != start {
                here = came[&here];
                path.push(here);
            }
            path.reverse();
            return Some(path);
        }
        if came.len() > MAX_NODES {
            return None;
        }
        for next in steps(v, cur, goal) {
            let far = (next.0 - start.0).abs().max((next.2 - start.2).abs()) > RADIUS;
            if !far && !came.contains_key(&next) {
                came.insert(next, cur);
                queue.push_back(next);
            }
        }
    }
    None
}

/// The route to the reachable cell with the lowest `score`, if any cell scores below the start.
pub fn closest(v: &dyn View, start: Cell, score: &dyn Fn(Cell) -> i64) -> Option<Vec<Cell>> {
    let mut best = (score(start), start);
    let mut came: HashMap<Cell, Cell> = HashMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(cur) = queue.pop_front() {
        if came.len() > MAX_NODES {
            break;
        }
        for next in steps(v, cur, &|_| false) {
            let far = (next.0 - start.0).abs().max((next.2 - start.2).abs()) > RADIUS;
            if !far && !came.contains_key(&next) {
                came.insert(next, cur);
                queue.push_back(next);
                if score(next) < best.0 {
                    best = (score(next), next);
                }
            }
        }
    }
    if best.1 == start {
        return None;
    }
    let mut path = vec![best.1];
    let mut here = best.1;
    while here != start {
        here = came[&here];
        path.push(here);
    }
    path.reverse();
    Some(path)
}
