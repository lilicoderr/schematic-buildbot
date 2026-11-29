//! Walking around pillars: a straight line when it is free, else a bounded A* over the island's
//! cells, and the farthest waypoint of its path that a straight walk still reaches.

use crate::survival::combat::grid::Grid;
use crate::world::{BlockPos, Vec3};
use std::collections::{BinaryHeap, HashMap};

/// Most cells opened per search.
const BUDGET: usize = 6000;

fn free(grid: &dyn Grid, x: i32, y: i32, z: i32) -> bool {
    !grid.kind(BlockPos::new(x, y, z)).is_solid() && !grid.kind(BlockPos::new(x, y + 1, z)).is_solid() && grid.kind(BlockPos::new(x, y - 1, z)).is_solid()
}

/// A straight walk from `a` to `b` over free, floored cells (sampled every 0.4 blocks).
pub fn straight_ok(grid: &dyn Grid, a: Vec3, b: Vec3) -> bool {
    let y = a.y.floor() as i32;
    let n = (a.horiz_dist(b) / 0.4).ceil().max(1.0) as i32;
    (0..=n).all(|i| {
        let f = f64::from(i) / f64::from(n);
        free(grid, (a.x + (b.x - a.x) * f).floor() as i32, y, (a.z + (b.z - a.z) * f).floor() as i32)
    })
}

/// The next point to walk toward on the way to `to`.
pub fn next_step(grid: &dyn Grid, feet: Vec3, to: Vec3) -> Vec3 {
    let y = feet.y.floor() as i32;
    if !grid.kind(BlockPos::new(feet.x.floor() as i32, y - 1, feet.z.floor() as i32)).is_solid() || straight_ok(grid, feet, to) {
        return to;
    }
    let start = (feet.x.floor() as i32, feet.z.floor() as i32);
    let goal = (to.x.floor() as i32, to.z.floor() as i32);
    let h = |c: (i32, i32)| f64::from((c.0 - goal.0).abs().max((c.1 - goal.1).abs()));
    let mut open = BinaryHeap::new();
    let mut best: HashMap<(i32, i32), f64> = HashMap::new();
    let mut came: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    open.push((std::cmp::Reverse((h(start) * 100.0) as i64), start));
    best.insert(start, 0.0);
    let mut opened = 0;
    while let Some((_, c)) = open.pop() {
        if c == goal {
            let mut path = vec![c];
            let mut at = c;
            while let Some(&p) = came.get(&at) {
                path.push(p);
                at = p;
            }
            path.reverse();
            // the farthest waypoint a straight walk still reaches
            let pt = |c: (i32, i32)| Vec3::new(f64::from(c.0) + 0.5, feet.y, f64::from(c.1) + 0.5);
            let far = path.iter().rev().find(|&&w| straight_ok(grid, feet, pt(w))).copied().unwrap_or(path.get(1).copied().unwrap_or(goal));
            return pt(far);
        }
        opened += 1;
        if opened > BUDGET {
            break;
        }
        let g = best[&c];
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let n = (c.0 + dx, c.1 + dz);
            let diag = dx != 0 && dz != 0;
            if !free(grid, n.0, y, n.1) || (diag && !(free(grid, c.0 + dx, y, c.1) && free(grid, c.0, y, c.1 + dz))) {
                continue;
            }
            let cost = g + if diag { 1.414 } else { 1.0 };
            if best.get(&n).is_none_or(|&b| cost < b) {
                best.insert(n, cost);
                came.insert(n, c);
                open.push((std::cmp::Reverse(((cost + h(n)) * 100.0) as i64), n));
            }
        }
    }
    to
}
