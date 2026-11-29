//! Plan B, pillar: jump and place a block under the bot's own feet to rise out of melee reach
//! (the bot always stands on blocks, never hovers). Against archers it rises two blocks and
//! wraps the top into an air box: ledge blocks, the four sides at foot and head height, and the
//! head-height corners. Blocks are not recovered afterwards.

use super::field::SIDES;
use super::grid::Grid;
use super::view::{Decision, View};
use crate::nav::{feet_cell, Cell};
use crate::world::{BlockPos, Vec3};

/// Blocks to rise with no archers about (a zombie is 1.95 tall: 2 is out of reach, 3 is safe).
pub const RISE_MELEE: i32 = 3;
/// With archers the tower stays low and the box does the protecting.
pub const RISE_ARCHERS: i32 = 2;
/// Blocks of the air box: 4 ledges, 4 foot sides, 4 head sides, 4 head corners.
pub const BOX_BLOCKS: i32 = 16;
/// The feet must clear the top of the placed-on block by this much before the place packet.
const CLEAR: f64 = 0.005;

#[derive(Debug, Default, Clone)]
pub struct Pillar {
    /// The feet cell height where the climb began.
    pub base: Option<i32>,
    /// Blocks to rise, and whether the top is wrapped.
    pub rise: i32,
    pub boxed: bool,
}

/// The cells of the air box around a bot standing in `c`, in an order in which each has a
/// neighbour to be placed against.
pub fn air_box(c: Cell) -> Vec<BlockPos> {
    let mut out = Vec::with_capacity(16);
    for dy in [-1, 0, 1] {
        for (dx, dz) in SIDES {
            out.push(BlockPos::new(c.0 + dx, c.1 + dy, c.2 + dz));
        }
    }
    for (dx, dz) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        out.push(BlockPos::new(c.0 + dx, c.1 + 1, c.2 + dz));
    }
    out
}

/// The top of the first solid block under the feet column: the height the feet stand on.
fn support_top(grid: &dyn Grid, feet: Vec3) -> Option<i32> {
    let c = feet_cell(feet);
    (0..8).map(|d| c.1 - 1 - d).find(|y| grid.kind(BlockPos::new(c.0, *y, c.2)).is_solid()).map(|y| y + 1)
}

/// Blocks still missing from the box.
pub fn box_missing(grid: &dyn Grid, c: Cell) -> Vec<BlockPos> {
    air_box(c).into_iter().filter(|p| !grid.kind(*p).is_solid()).collect()
}

impl Pillar {
    pub fn new(archers: bool) -> Pillar {
        Pillar { base: None, rise: if archers { RISE_ARCHERS } else { RISE_MELEE }, boxed: archers }
    }

    /// The next tick of the climb or of the box; `None` when there is nothing left to do.
    pub fn step(&mut self, v: &View) -> Option<Decision> {
        let c = feet_cell(v.feet);
        let top = support_top(v.grid, v.feet)?;
        let base = *self.base.get_or_insert(top);
        let height = top - base;
        let grounded = v.feet.y - f64::from(top) < 0.01;
        if height < self.rise {
            if v.blocks <= 0 {
                return None;
            }
            if grounded {
                return Some(Decision::Rise { place: None });
            }
            let ready = v.feet.y >= f64::from(top) + 1.0 + CLEAR;
            let place = ready.then(|| BlockPos::new(c.0, top, c.2));
            return Some(Decision::Rise { place });
        }
        if !grounded {
            return Some(Decision::Hold { face: Vec3::new(v.feet.x + 1.0, v.feet.y + 1.6, v.feet.z) });
        }
        if self.boxed && v.blocks > 0 {
            if let Some(at) = box_missing(v.grid, c).first() {
                return super::planb::place_or_push(v, *at);
            }
        }
        None
    }

    /// Climbed and (when needed) walled in: nothing more to build.
    pub fn done(&self, v: &View) -> bool {
        let Some(top) = support_top(v.grid, v.feet) else { return false };
        self.base.is_some_and(|b| top - b >= self.rise) && (!self.boxed || box_missing(v.grid, feet_cell(v.feet)).is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::TestGrid;

    #[test]
    fn the_box_has_sixteen_cells_and_each_has_a_neighbour_earlier_or_below() {
        let c = (0, 66, 0);
        let b = air_box(c);
        assert_eq!(b.len(), BOX_BLOCKS as usize);
        assert!(!b.contains(&BlockPos::new(0, 66, 0)) && !b.contains(&BlockPos::new(0, 67, 0)));
        let mut g = TestGrid::flat(64);
        g.fill((0, 64, 0), (0, 65, 0), crate::survival::combat::grid::Kind::Build);
        for (i, p) in b.iter().enumerate() {
            let near = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
            let ok = near.iter().any(|d| {
                let q = BlockPos::new(p.x + d.0, p.y + d.1, p.z + d.2);
                g.kind(q).is_solid() || b[..i].contains(&q)
            });
            assert!(ok, "{p:?} has nothing to be placed against");
        }
    }
}
