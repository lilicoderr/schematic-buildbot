//! Lava from a bucket: where it would flow (simulated before it is poured) and where pouring
//! it blocks or burns a crowd without ever touching the bot's own way out. Never picked up.

use super::field::SIDES;
use super::grid::{Grid, Kind};
use super::view::View;
use crate::nav::{feet_cell, Cell};
use crate::world::{BlockPos, Vec3};
use std::collections::{HashSet, VecDeque};

/// Overworld lava spreads this far over level ground.
pub const SPREAD: i32 = 3;
/// Never pour this close to the bot (block centres), nor where the flow reaches within it.
pub const SAFE_DIST: f64 = 3.0;
/// Bucket placement reach, eye to the target cell centre.
pub const REACH: f64 = 4.5;
const MAX_CELLS: usize = 120;

/// Every cell lava poured at `src` ends up in (the source included): down through air, then
/// `SPREAD` steps sideways at each floor it lands on.
pub fn flow(grid: &dyn Grid, src: BlockPos) -> Vec<BlockPos> {
    let mut seen: HashSet<BlockPos> = HashSet::new();
    let mut out = Vec::new();
    let mut queue = VecDeque::from([(src, SPREAD)]);
    while let Some((p, left)) = queue.pop_front() {
        if out.len() >= MAX_CELLS || !seen.insert(p) || grid.kind(p) != Kind::Air && p != src {
            continue;
        }
        out.push(p);
        let below = BlockPos::new(p.x, p.y - 1, p.z);
        if grid.kind(below) == Kind::Air {
            queue.push_back((below, SPREAD));
        } else if left > 0 {
            for (dx, dz) in SIDES {
                queue.push_back((BlockPos::new(p.x + dx, p.y, p.z + dz), left - 1));
            }
        }
    }
    out
}

fn centre(p: BlockPos) -> Vec3 {
    Vec3::new(f64::from(p.x) + 0.5, f64::from(p.y) + 0.5, f64::from(p.z) + 0.5)
}

/// Melee mobs standing in `cells` or within a block of them: the ones it stops or burns.
fn caught(v: &View, cells: &[BlockPos]) -> usize {
    v.mobs
        .iter()
        .filter(|m| !matches!(m.kind(), super::mobs::MobKind::Skeleton | super::mobs::MobKind::Creeper))
        .filter(|m| cells.iter().any(|c| (centre(*c).x - m.pos.x).abs() < 1.2 && (centre(*c).z - m.pos.z).abs() < 1.2 && (f64::from(c.y) - m.pos.y).abs() < 2.0))
        .count()
}

/// The best cell to pour lava into, with the cells it would flow over. `keep` are the cells of
/// the bot's way out. `None` when no cell is safe, reachable and catches at least two mobs.
pub fn pour_spot(v: &View, keep: &[Cell]) -> Option<(BlockPos, Vec<BlockPos>)> {
    let me = feet_cell(v.feet);
    let eye = Vec3::new(v.feet.x, v.feet.y + 1.62, v.feet.z);
    let mut best: Option<(usize, BlockPos, Vec<BlockPos>)> = None;
    for (dx, dy, dz) in (-5..=5).flat_map(|x| (-2..=1).flat_map(move |y| (-5..=5).map(move |z| (x, y, z)))) {
        {
            let at = BlockPos::new(me.0 + dx, me.1 + dy, me.2 + dz);
            let c = centre(at);
            if v.grid.kind(at) != Kind::Air || !v.grid.kind(BlockPos::new(at.x, at.y - 1, at.z)).is_solid() {
                continue;
            }
            if c.dist(v.feet) < SAFE_DIST || eye.dist(c) > REACH {
                continue;
            }
            let cells = flow(v.grid, at);
            // flow near the bot, on its way out, or on its own level next to it is forbidden
            let near = cells.iter().any(|p| (centre(*p).x - v.feet.x).hypot(centre(*p).z - v.feet.z) < SAFE_DIST - 0.5 && (p.y - me.1).abs() <= 2);
            let on_path = cells.iter().any(|p| keep.iter().any(|k| k.0 == p.x && k.2 == p.z && (k.1 - p.y).abs() <= 1));
            if near || on_path {
                continue;
            }
            let n = caught(v, &cells);
            if n >= 2 && best.as_ref().is_none_or(|b| n > b.0) {
                best = Some((n, at, cells));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::TestGrid;

    #[test]
    fn lava_spreads_three_blocks_on_the_flat_and_falls_down_holes() {
        let g = TestGrid::flat(64);
        let cells = flow(&g, BlockPos::new(0, 64, 0));
        assert!(cells.contains(&BlockPos::new(3, 64, 0)) && !cells.contains(&BlockPos::new(4, 64, 0)));
        let mut hole = TestGrid::flat(64);
        hole.fill((0, 60, 0), (0, 63, 0), Kind::Air);
        assert!(flow(&hole, BlockPos::new(0, 64, 0)).contains(&BlockPos::new(0, 60, 0)));
    }
}
