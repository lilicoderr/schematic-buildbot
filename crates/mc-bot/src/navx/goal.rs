use super::Cell;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Goal {
    /// Stand exactly in this feet cell.
    Block(Cell),
    /// Within `r` blocks (euclidean, squared compare) of the cell.
    Near(Cell, i32),
    /// Any height at this column.
    Xz(i32, i32),
    /// Any column at this height.
    Y(i32),
    /// Any of the goals.
    Any(Vec<Goal>),
}

const STEP: i64 = 5; // cheapest horizontal step
const UP: i64 = 8; // cheapest climb per block

fn octile(dx: i64, dz: i64) -> i64 {
    let (a, b) = (dx.abs(), dz.abs());
    STEP * (a + b) - 3 * a.min(b)
}

impl Goal {
    pub fn reached(&self, c: Cell) -> bool {
        match self {
            Goal::Block(g) => c == *g,
            Goal::Near(g, r) => {
                let (dx, dy, dz) = (c.0 - g.0, c.1 - g.1, c.2 - g.2);
                dx * dx + dy * dy + dz * dz <= r * r
            }
            Goal::Xz(x, z) => c.0 == *x && c.2 == *z,
            Goal::Y(y) => c.1 == *y,
            Goal::Any(v) => v.iter().any(|g| g.reached(c)),
        }
    }

    /// Admissible lower bound of the cost to reach the goal.
    pub fn h(&self, c: Cell) -> u32 {
        let v = match self {
            Goal::Block(g) => octile((c.0 - g.0) as i64, (c.2 - g.2) as i64) + UP * (g.1 - c.1).max(0) as i64,
            Goal::Near(g, r) => {
                let d = octile((c.0 - g.0) as i64, (c.2 - g.2) as i64) - 8 * *r as i64;
                d.max(0) + UP * ((g.1 - r) - c.1).max(0) as i64
            }
            Goal::Xz(x, z) => octile((c.0 - x) as i64, (c.2 - z) as i64),
            Goal::Y(y) => UP * (y - c.1).max(0) as i64,
            Goal::Any(v) => v.iter().map(|g| g.h(c) as i64).min().unwrap_or(0),
        };
        v.max(0) as u32
    }
}
