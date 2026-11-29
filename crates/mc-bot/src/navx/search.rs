use super::{moves_from, Cell, Cfg, Goal, Grid, Move};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub moves: Vec<Move>,
    /// The path ends in the goal (false: best-effort partial path after the node budget ran out).
    pub complete: bool,
    pub cost: u32,
    pub expanded: usize,
}

impl Plan {
    pub fn end(&self, start: Cell) -> Cell {
        self.moves.last().map_or(start, |m| m.to)
    }
}

type Key = (Cell, bool);

fn unwind(came: &HashMap<Key, Move>, start: Cell, mut at: Key) -> Vec<Move> {
    let mut path = Vec::new();
    while at != (start, false) {
        let m = came[&at];
        path.push(m);
        at = (m.from, m.from_placed);
    }
    path.reverse();
    path
}

/// A* from `start` to `goal`. When the node budget runs out the path to the expanded cell that
/// looked closest to the goal is returned with `complete == false` (the caller walks it, then plans again).
pub fn plan(g: &dyn Grid, cfg: &Cfg, start: Cell, goal: &Goal) -> Plan {
    plan_with(g, cfg, start, &|c| goal.reached(c), &|c| goal.h(c))
}

/// [`plan`] with the goal given as closures: `reached` and an admissible heuristic `h` (0 = nearest match).
pub fn plan_with(g: &dyn Grid, cfg: &Cfg, start: Cell, reached: &dyn Fn(Cell) -> bool, h: &dyn Fn(Cell) -> u32) -> Plan {
    let s0: Key = (start, false);
    let mut best: HashMap<Key, u32> = HashMap::from([(s0, 0)]);
    let mut came: HashMap<Key, Move> = HashMap::new();
    let mut open = BinaryHeap::from([Reverse((h(start), 0u32, s0))]);
    let mut expanded = 0;
    let mut closest = (h(start), 0u32, s0);
    while let Some(Reverse((_, cost, key))) = open.pop() {
        let cur = key.0;
        if cost > best[&key] {
            continue;
        }
        if reached(cur) {
            return Plan { moves: unwind(&came, start, key), complete: true, cost, expanded };
        }
        let hc = h(cur);
        if (hc, cost) < (closest.0, closest.1) {
            closest = (hc, cost, key);
        }
        expanded += 1;
        if expanded > cfg.max_nodes {
            break;
        }
        for m in moves_from(g, cfg, cur, key.1) {
            let ng = cost + m.cost;
            let k = (m.to, m.placed);
            if best.get(&k).is_none_or(|&old| ng < old) {
                best.insert(k, ng);
                came.insert(k, m);
                open.push(Reverse((ng + h(m.to), ng, k)));
            }
        }
    }
    Plan { moves: unwind(&came, start, closest.2), complete: false, cost: closest.1, expanded }
}

/// Incremental follower: keeps a plan, hands out the next move, replans when the world changed
/// under the remaining path, when a move is no longer legal, or when a partial path ran out.
pub struct Navigator {
    pub goal: Goal,
    pub cfg: Cfg,
    path: Vec<Move>,
    idx: usize,
    complete: bool,
    pub replans: usize,
}

impl Navigator {
    pub fn new(goal: Goal, cfg: Cfg) -> Self {
        Navigator { goal, cfg, path: Vec::new(), idx: 0, complete: false, replans: 0 }
    }

    fn remaining(&self) -> &[Move] {
        &self.path[self.idx..]
    }

    /// Cells the rest of the path depends on (stand, head, floor, and the block above the head).
    fn touched(&self) -> HashSet<Cell> {
        let mut s = HashSet::new();
        for m in self.remaining() {
            for c in [m.from, m.to] {
                for dy in -2..=2 {
                    s.insert((c.0, c.1 + dy, c.2));
                }
            }
        }
        s
    }

    fn legal(&self, g: &dyn Grid) -> bool {
        self.remaining().iter().all(|m| moves_from(g, &self.cfg, m.from, m.from_placed).iter().any(|x| x.kind == m.kind && x.to == m.to))
    }

    /// The move to make from `pos`. `changed` lists blocks that changed since the last call.
    /// None: at the goal, or no way forward.
    pub fn next(&mut self, g: &dyn Grid, pos: Cell, changed: &[Cell]) -> Option<Move> {
        if self.goal.reached(pos) {
            return None;
        }
        let on_path = self.remaining().first().is_some_and(|m| m.from == pos);
        let stale = changed.iter().any(|c| self.touched().contains(c)) || (on_path && !self.legal(g));
        let spent = self.remaining().is_empty() && !self.complete;
        if !on_path || stale || spent || self.remaining().is_empty() {
            let p = plan(g, &self.cfg, pos, &self.goal);
            self.replans += 1;
            self.path = p.moves;
            self.idx = 0;
            self.complete = p.complete;
        }
        let m = self.path.get(self.idx).copied()?;
        self.idx += 1;
        Some(m)
    }
}
