//! The void under the End: edge distance and guard blocks. Falling below y 0 kills.

use super::EndAct;
use crate::survival::combat::grid::Grid;
use crate::world::{BlockPos, Vec3};

/// Stay this far from an edge on the main island.
pub const EDGE_MARGIN: f64 = 3.0;
/// A column with nothing solid this far down is a void column.
const DEPTH: i32 = 6;

/// No solid block within `DEPTH` below the cell `x,z` starting at height `y` (feet level).
pub fn void_column(grid: &dyn Grid, x: i32, y: i32, z: i32) -> bool {
    (1..=DEPTH).all(|d| !grid.kind(BlockPos::new(x, y - d, z)).is_solid())
}

/// Horizontal distance from the feet to the nearest void column within `scan` blocks.
pub fn edge_distance(grid: &dyn Grid, feet: Vec3, scan: i32) -> f64 {
    let (cx, cz, y) = (feet.x.floor() as i32, feet.z.floor() as i32, feet.y.floor() as i32);
    let mut best = f64::MAX;
    for dx in -scan..=scan {
        for dz in -scan..=scan {
            if void_column(grid, cx + dx, y, cz + dz) {
                let d = (f64::from(cx + dx) + 0.5 - feet.x).hypot(f64::from(cz + dz) + 0.5 - feet.z);
                best = best.min(d);
            }
        }
    }
    best
}

/// Standing here is safe enough: ground below and an edge margin (or a guard ring).
pub fn safe_stand(grid: &dyn Grid, feet: Vec3, margin: f64) -> bool {
    let (x, y, z) = (feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32);
    !void_column(grid, x, y, z) && edge_distance(grid, feet, margin.ceil() as i32) >= margin
}

/// A step to `to` is allowed: it stands on something and does not end next to the void
/// unless it is a tower top (`allow_edge`, the guard blocks come first there).
pub fn step_ok(grid: &dyn Grid, to: Vec3, allow_edge: bool) -> bool {
    if allow_edge {
        let (x, y, z) = (to.x.floor() as i32, to.y.floor() as i32, to.z.floor() as i32);
        !void_column(grid, x, y, z)
    } else {
        safe_stand(grid, to, EDGE_MARGIN)
    }
}

/// On a small platform: the first side cell at foot level that has no floor, to close with a
/// block so a stumble cannot go over the edge.
pub fn guard_block(grid: &dyn Grid, feet: Vec3) -> Option<EndAct> {
    let (x, y, z) = (feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32);
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let floor = BlockPos::new(x + dx, y - 1, z + dz);
        if !grid.kind(floor).is_solid() && !grid.kind(BlockPos::new(x + dx, y, z + dz)).is_solid() {
            return Some(EndAct::Place { at: floor });
        }
    }
    None
}

/// Knocked off an edge (airborne over a void column): a block under the feet before the fall
/// gets going (the mid-air clutch of `moves::clutch`, here as one act of the decision).
pub fn clutch(grid: &dyn Grid, feet: Vec3, on_ground: bool, blocks: i32) -> Option<EndAct> {
    if on_ground || blocks <= 0 {
        return None;
    }
    let (x, y, z) = (feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32);
    void_column(grid, x, y, z).then_some(EndAct::Place { at: BlockPos::new(x, y - 1, z) })
}
