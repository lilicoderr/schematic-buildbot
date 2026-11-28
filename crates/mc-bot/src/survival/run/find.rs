//! Picking what to mine: the source blocks in the loaded world and, for each, the cells from
//! which it can be worked. Ores count only when a face of them is open (no x-ray).

use super::ground::{is_ore, passable};
use super::safety::{at, safe_to_dig, View, SIDES};
use crate::nav::{cell_feet, Cell};
use crate::survival::act::terrain::visible_face;
use crate::world::{eye_to_box, BlockPos, Vec3, EYE_HEIGHT};
use std::collections::{HashMap, HashSet};

const RADIUS: i32 = 40;
const DOWN: i32 = 20;
const UP: i32 = 12;
const KEEP: usize = 48;
const REACH: f64 = 4.2;

fn exposed(view: &View, p: BlockPos) -> bool {
    SIDES.iter().any(|&s| view(p.offset(s)).is_some_and(passable))
}

/// A log counts as part of a tree only with leaves near: logs in buildings are left alone.
fn tree(view: &View, p: BlockPos) -> bool {
    let leaf = |dx, dy, dz| view(BlockPos::new(p.x + dx, p.y + dy, p.z + dz)).is_some_and(|n| n.ends_with("_leaves"));
    (-2..=2).any(|dx| (-2..=2).any(|dz| (0..=7).any(|dy| leaf(dx, dy, dz))))
}

/// Minable blocks of `names` around `from`: the nearest ones overall and the nearest open ones.
pub fn targets(view: &View, from: Cell, names: &[&str], banned: &HashSet<BlockPos>) -> Vec<BlockPos> {
    let mut found: Vec<(i32, bool, BlockPos)> = Vec::new();
    for x in from.0 - RADIUS..=from.0 + RADIUS {
        for z in from.2 - RADIUS..=from.2 + RADIUS {
            for y in from.1 - DOWN..=from.1 + UP {
                let p = BlockPos::new(x, y, z);
                let Some(n) = view(p).filter(|n| names.contains(n)) else { continue };
                let open = exposed(view, p);
                if banned.contains(&p) || (is_ore(n) && !open) || !safe_to_dig(view, p) {
                    continue;
                }
                if n.ends_with("_log") && !tree(view, p) {
                    continue;
                }
                let d = (x - from.0).abs() + (z - from.2).abs() + 2 * (y - from.1).abs();
                found.push((d, open, p));
            }
        }
    }
    found.sort_by_key(|f| (f.0, f.2.x, f.2.y, f.2.z));
    let open = found.iter().filter(|f| f.1).take(KEEP);
    let mut out: Vec<BlockPos> = open.chain(found.iter().take(KEEP)).map(|f| f.2).collect();
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(*p));
    out
}

/// Cell → a target that can be broken from there (once the way to the cell is dug).
pub fn work_cells(view: &View, targets: &[BlockPos]) -> HashMap<Cell, BlockPos> {
    let mut out = HashMap::new();
    for &t in targets {
        // beside the target at feet or head height, or right below it: always in sight
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for dy in [0, 1] {
                out.entry((t.x + dx, t.y - dy, t.z + dz)).or_insert(t);
            }
        }
        out.entry((t.x, t.y - 2, t.z)).or_insert(t);
    }
    let solid = |p: BlockPos| view(p).is_none_or(|n| !passable(n));
    for &t in targets.iter().filter(|t| exposed(view, **t)) {
        for dx in -3..=3 {
            for dz in -3..=3 {
                for dy in -4..=2 {
                    let c = (t.x + dx, t.y + dy, t.z + dz);
                    if out.contains_key(&c) || (dx == 0 && dz == 0 && dy > -2) || solid(at(c)) {
                        continue;
                    }
                    let feet = cell_feet(c);
                    let eye = Vec3::new(feet.x, feet.y + EYE_HEIGHT, feet.z);
                    if eye_to_box(feet, t) <= REACH && visible_face(&solid, eye, t).is_some() {
                        out.insert(c, t);
                    }
                }
            }
        }
    }
    out
}
