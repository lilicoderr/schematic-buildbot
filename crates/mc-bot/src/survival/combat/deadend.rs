//! Dead-end detection that does not depend on where the mobs are now. From the cell and its
//! direct neighbours, count the vertex-disjoint ways out to `RING` blocks away (a small max flow).
//! Four or more ways are open ground. Two or three are enough only when two of them leave in
//! clearly different directions (a corner, or a corridor open at both ends). Anything else is a
//! pocket that a few mobs seal.

use super::field::steps;
use super::grid::Grid;
use crate::nav::Cell;
use std::collections::{HashMap, HashSet, VecDeque};

pub const RING: i32 = 9;
/// This many disjoint ways out are open ground whatever their directions.
const OPEN: u32 = 4;

fn far(a: Cell, b: Cell) -> bool {
    (a.0 - b.0).abs().max((a.2 - b.2).abs()) >= RING
}

/// Search node: a cell's entry (false) or exit (true) half.
type Node = (Cell, bool);

#[derive(Default)]
struct Flow {
    used: HashSet<Cell>,
    edges: HashSet<(Cell, Cell)>,
}

impl Flow {
    fn augment(&mut self, grid: &dyn Grid, start: Cell, sources: &[Cell]) -> bool {
        let mut parent: HashMap<Node, Option<Node>> = HashMap::new();
        let mut queue = VecDeque::new();
        for &s in sources {
            if !self.used.contains(&s) {
                parent.insert((s, false), None);
                queue.push_back((s, false));
            }
        }
        while let Some(node) = queue.pop_front() {
            let (c, exit) = node;
            if exit && far(start, c) {
                self.apply(&parent, node);
                return true;
            }
            let mut next: Vec<Node> = Vec::new();
            if !exit {
                if !self.used.contains(&c) {
                    next.push((c, true));
                }
                next.extend(self.edges.iter().filter(|e| e.1 == c).map(|e| (e.0, true)));
            } else {
                if self.used.contains(&c) {
                    next.push((c, false));
                }
                let open = steps(grid, c).into_iter().filter(|n| !self.edges.contains(&(c, *n)));
                next.extend(open.filter(|n| !sources.contains(n)).map(|n| (n, false)));
            }
            for n in next {
                if parent.len() < 3000 && !parent.contains_key(&n) {
                    parent.insert(n, Some(node));
                    queue.push_back(n);
                }
            }
        }
        false
    }

    fn apply(&mut self, parent: &HashMap<Node, Option<Node>>, end: Node) {
        let mut n = end;
        while let Some(Some(p)) = parent.get(&n).copied() {
            match (p.1, n.1) {
                _ if p.0 == n.0 && !p.1 => drop(self.used.insert(n.0)),
                _ if p.0 == n.0 => drop(self.used.remove(&n.0)),
                (true, false) => drop(self.edges.insert((p.0, n.0))),
                _ => drop(self.edges.remove(&(n.0, p.0))),
            }
            n = p;
        }
    }

    /// Where the path leaving `from` is after a few steps.
    fn heading(&self, from: Cell) -> Cell {
        let mut c = from;
        for _ in 0..4 {
            match self.edges.iter().find(|e| e.0 == c) {
                Some(e) => c = e.1,
                None => break,
            }
        }
        c
    }
}

/// True when `c` is not a place to retreat to or make a stand at.
pub fn is_dead_end(grid: &dyn Grid, c: Cell) -> bool {
    let mut sources = vec![c];
    sources.extend(steps(grid, c));
    let mut flow = Flow::default();
    let mut ways = 0;
    while ways < OPEN && flow.augment(grid, c, &sources) {
        ways += 1;
    }
    if !(2..OPEN).contains(&ways) {
        return ways < 2;
    }
    // the paths start at the sources that no flow enters
    let starts = sources.iter().copied().filter(|s| flow.used.contains(s) && !flow.edges.iter().any(|e| e.1 == *s));
    let dirs: Vec<(f64, f64)> = starts
        .map(|s| flow.heading(s))
        .map(|h| (f64::from(h.0 - c.0), f64::from(h.2 - c.2)))
        .map(|d| (d.0 / d.0.hypot(d.1).max(1e-9), d.1 / d.0.hypot(d.1).max(1e-9)))
        .collect();
    // fine when two of them part by roughly a right angle or more
    !dirs.iter().enumerate().any(|(i, a)| dirs[i + 1..].iter().any(|b| a.0 * b.0 + a.1 * b.1 < 0.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::{Kind, TestGrid};

    /// A walled corridor of the given width along +x from x=0, closed at x=0 if `closed`.
    pub fn corridor(width: i32, closed: bool) -> TestGrid {
        let mut g = TestGrid::flat(64);
        g.fill((-14, 64, -1), (14, 66, -1), Kind::Solid);
        g.fill((-14, 64, width), (14, 66, width), Kind::Solid);
        if closed {
            g.fill((0, 64, 0), (0, 66, width - 1), Kind::Solid);
        }
        g
    }

    #[test]
    fn corridors_with_one_mouth_are_dead_ends() {
        for width in [1, 2, 3] {
            assert!(is_dead_end(&corridor(width, true), (2, 64, 0)), "width {width}");
            assert!(!is_dead_end(&corridor(width, false), (2, 64, 0)), "width {width}");
        }
    }

    #[test]
    fn open_ground_and_a_wall_at_the_back_are_fine() {
        let mut g = TestGrid::flat(64);
        assert!(!is_dead_end(&g, (0, 64, 0)));
        g.fill((-1, 64, -6), (-1, 66, 6), Kind::Solid);
        assert!(!is_dead_end(&g, (0, 64, 0)));
        // the inside of a corner
        g.fill((-1, 64, -1), (6, 66, -1), Kind::Solid);
        assert!(!is_dead_end(&g, (0, 64, 0)));
    }

    #[test]
    fn a_room_with_one_door_is_a_dead_end() {
        let mut g = TestGrid::flat(64);
        g.fill((-4, 64, -4), (4, 66, 4), Kind::Solid);
        g.fill((-3, 64, -3), (3, 66, 3), Kind::Air);
        g.fill((4, 64, 0), (4, 65, 0), Kind::Air);
        assert!(is_dead_end(&g, (-2, 64, 0)));
    }
}
