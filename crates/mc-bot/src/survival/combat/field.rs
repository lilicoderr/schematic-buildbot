//! Walking geometry for fights: standable cells, steps, ledges, roofs and flood fills.

use super::grid::{Grid, Kind};
use crate::nav::Cell;
use crate::world::BlockPos;
use std::collections::{HashMap, VecDeque};

pub fn at(grid: &dyn Grid, c: Cell, dy: i32) -> Kind {
    grid.kind(BlockPos::new(c.0, c.1 + dy, c.2))
}

pub const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Two free blocks over a floor, with no water, and no lava or fire beside or under it.
pub fn standable(grid: &dyn Grid, c: Cell) -> bool {
    if at(grid, c, 0) != Kind::Air || at(grid, c, 1) != Kind::Air {
        return false;
    }
    if !matches!(at(grid, c, -1), Kind::Solid | Kind::Build) {
        return false;
    }
    !SIDES.iter().any(|s| (-1..=0).any(|dy| at(grid, (c.0 + s.0, c.1, c.2 + s.1), dy) == Kind::Hazard))
}

/// Cells one move away: level, one up (with head room) or down at most two.
pub fn steps(grid: &dyn Grid, c: Cell) -> Vec<Cell> {
    let mut out = Vec::with_capacity(4);
    for (dx, dz) in SIDES {
        let (x, z) = (c.0 + dx, c.2 + dz);
        if standable(grid, (x, c.1, z)) {
            out.push((x, c.1, z));
        } else if at(grid, c, 2) == Kind::Air && standable(grid, (x, c.1 + 1, z)) {
            out.push((x, c.1 + 1, z));
        } else if !at(grid, (x, c.1, z), 0).is_solid() && !at(grid, (x, c.1, z), 1).is_solid() {
            for d in 1..=2 {
                if standable(grid, (x, c.1 - d, z)) {
                    out.push((x, c.1 - d, z));
                    break;
                }
                if at(grid, (x, c.1, z), -d) != Kind::Air {
                    break;
                }
            }
        }
    }
    out
}

/// A neighbouring column drops three or more blocks, or into water or lava: knockback is fatal.
pub fn ledge(grid: &dyn Grid, c: Cell) -> bool {
    SIDES.iter().any(|(dx, dz)| {
        let n = (c.0 + dx, c.1, c.2 + dz);
        if at(grid, n, 0).is_solid() {
            return false;
        }
        matches!(at(grid, n, 0), Kind::Hazard | Kind::Water) || (1..=3).all(|d| !at(grid, n, -d).is_solid())
    })
}

/// A column that kills whoever is knocked into it from level `c.1`: open at body height, with
/// lava or fire in or under it, or a drop of three blocks or more.
fn deadly(grid: &dyn Grid, c: Cell) -> bool {
    if at(grid, c, 0).is_solid() || at(grid, c, 1).is_solid() {
        return false;
    }
    at(grid, c, 0) == Kind::Hazard || at(grid, c, -1) == Kind::Hazard || (1..=3).all(|d| !at(grid, c, -d).is_solid())
}

/// A deadly column within two moves: one knockback away. No place to take hits.
pub fn near_drop(grid: &dyn Grid, c: Cell) -> bool {
    const TWO: [((i32, i32), (i32, i32)); 8] = [
        ((1, 0), (2, 0)), ((-1, 0), (-2, 0)), ((0, 1), (0, 2)), ((0, -1), (0, -2)),
        ((1, 0), (1, 1)), ((0, 1), (-1, 1)), ((-1, 0), (-1, -1)), ((0, -1), (1, -1)),
    ];
    let to = |d: (i32, i32)| (c.0 + d.0, c.1, c.2 + d.1);
    SIDES.iter().any(|&d| deadly(grid, to(d))) || TWO.iter().any(|&(via, d)| !at(grid, to(via), 0).is_solid() && deadly(grid, to(d)))
}

/// Something solid within 16 blocks overhead (a cave or a house, not the open sky).
pub fn roofed(grid: &dyn Grid, c: Cell) -> bool {
    (2..=16).any(|dy| matches!(at(grid, c, dy), Kind::Solid | Kind::Build))
}

/// Whether a placed block lies within `r` blocks (a player's build to keep creepers away from).
pub fn near_build(grid: &dyn Grid, c: Cell, r: i32) -> bool {
    (-r..=r).any(|dx| (-r..=r).any(|dz| (-1..=2).any(|dy| at(grid, (c.0 + dx, c.1, c.2 + dz), dy) == Kind::Build)))
}

/// Distance (in steps) and predecessor of every cell reached.
pub struct Flood {
    pub start: Cell,
    pub seen: HashMap<Cell, (u32, Cell)>,
    /// Reached cells, nearest first.
    pub order: Vec<Cell>,
}

impl Flood {
    pub fn run(grid: &dyn Grid, start: Cell, max_steps: u32, allowed: &dyn Fn(Cell) -> bool) -> Flood {
        let mut seen = HashMap::from([(start, (0, start))]);
        let mut order = vec![start];
        let mut queue = VecDeque::from([start]);
        while let Some(c) = queue.pop_front() {
            let d = seen[&c].0;
            if d >= max_steps || order.len() > 900 {
                continue;
            }
            for n in steps(grid, c) {
                if !seen.contains_key(&n) && allowed(n) {
                    seen.insert(n, (d + 1, c));
                    order.push(n);
                    queue.push_back(n);
                }
            }
        }
        Flood { start, seen, order }
    }
    pub fn dist(&self, c: Cell) -> Option<u32> {
        self.seen.get(&c).map(|v| v.0)
    }
    /// The cells from the start to `to`, both included.
    pub fn path(&self, to: Cell) -> Vec<Cell> {
        let mut out = vec![to];
        let mut c = to;
        while c != self.start {
            c = self.seen[&c].1;
            out.push(c);
        }
        out.reverse();
        out
    }
}
