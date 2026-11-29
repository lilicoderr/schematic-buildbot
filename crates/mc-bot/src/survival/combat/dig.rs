//! Plan B, dig escape (planning only, not wired into the fight yet): two steps down in a
//! staircase, never straight down, then seal the way in behind. Every cell is checked for lava,
//! water and open air (a cave below) first.

use super::field::SIDES;
use super::grid::{Grid, Kind};
use crate::nav::Cell;
use crate::world::BlockPos;

/// A staircase two blocks down along `dir`.
#[derive(Debug, Clone, PartialEq)]
pub struct Stair {
    /// Blocks to break, in order: foot and head cell of each step.
    pub dig: Vec<BlockPos>,
    /// The cells to walk: from the start down to the second step.
    pub walk: Vec<Cell>,
    /// The cell to fill once below, closing the way in (the head cell of the first step).
    pub seal: BlockPos,
}

fn safe(grid: &dyn Grid, p: BlockPos) -> bool {
    let bad = |q: BlockPos| matches!(grid.kind(q), Kind::Hazard | Kind::Water | Kind::Unknown);
    let around = [(0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0), (0, -1, 0)];
    !around.iter().any(|d| bad(BlockPos::new(p.x + d.0, p.y + d.1, p.z + d.2)))
}

/// The staircase along `dir` from the feet cell `c`; `None` when its cells are not plain solid
/// ground, or lava, water or a cavity is next to any of them.
pub fn staircase(grid: &dyn Grid, c: Cell, dir: (i32, i32)) -> Option<Stair> {
    let mut dig = Vec::new();
    let mut walk = vec![c];
    let mut at = c;
    let mut seal = None;
    for step in 1..=2 {
        at = (at.0 + dir.0, at.1 - 1, at.2 + dir.1);
        let (foot, head) = (BlockPos::new(at.0, at.1, at.2), BlockPos::new(at.0, at.1 + 1, at.2));
        let floor = BlockPos::new(at.0, at.1 - 1, at.2);
        if !grid.kind(floor).is_solid() || grid.kind(floor) == Kind::Unknown || !safe(grid, foot) || !safe(grid, head) {
            return None;
        }
        for p in [head, foot] {
            if grid.kind(p) == Kind::Air {
                continue;
            }
            if !matches!(grid.kind(p), Kind::Solid | Kind::Build) {
                return None;
            }
            dig.push(p);
        }
        if step == 1 {
            seal = Some(head);
        }
        walk.push(at);
    }
    Some(Stair { dig, walk, seal: seal? })
}

/// The first safe direction, preferring the ones in `away` order (away from the mobs).
pub fn plan(grid: &dyn Grid, c: Cell, away: &[(i32, i32)]) -> Option<Stair> {
    away.iter().chain(SIDES.iter()).find_map(|d| staircase(grid, c, *d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::TestGrid;

    #[test]
    fn a_staircase_goes_two_down_sideways_and_is_sealed_behind() {
        let g = TestGrid::flat(64);
        let s = staircase(&g, (0, 64, 0), (1, 0)).expect("plain ground");
        assert_eq!(s.walk, vec![(0, 64, 0), (1, 63, 0), (2, 62, 0)]);
        assert_eq!(s.seal, BlockPos::new(1, 64, 0));
        assert!(s.dig.iter().all(|p| p.x >= 1), "never straight down: {:?}", s.dig);
    }

    #[test]
    fn lava_beside_a_step_rules_the_direction_out() {
        let mut g = TestGrid::flat(64);
        g.set.insert(BlockPos::new(2, 62, 1), Kind::Hazard);
        assert!(staircase(&g, (0, 64, 0), (1, 0)).is_none());
        let p = plan(&g, (0, 64, 0), &[(1, 0)]).expect("another way");
        assert_ne!(p.walk[1], (1, 63, 0));
    }
}
