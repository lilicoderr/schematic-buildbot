//! Picking what to mine: the source blocks in the loaded world and, for each, the cells from
//! which it can be worked. Ores count only when a face of them is open (no x-ray).

use super::ground::{is_ore, passable};
use super::safety::{at, View, SIDES};
use crate::nav::{cell_feet, Cell};
use crate::survival::act::terrain::visible_face;
use crate::world::{eye_to_box, BlockPos, Vec3, EYE_HEIGHT};
use std::collections::{HashMap, HashSet};

const RADIUS: i32 = 40;
const DOWN: i32 = 20;
const UP: i32 = 12;
const KEEP: usize = 48;
/// Only the nearest exposed targets get the sight-line search for work cells.
const RAYCAST_TARGETS: usize = 10;
/// Rings of the scan: a near ring that already holds enough is taken without looking further.
const RINGS: [i32; 3] = [10, 24, RADIUS];
const ENOUGH: usize = 1;
/// Open (exposed) stone this close is preferred to digging for the nearest stone.
const OPEN_NEAR: i32 = 30;
const REACH: f64 = 4.2;

fn exposed(view: &View, p: BlockPos) -> bool {
    SIDES.iter().any(|&s| view(p.offset(s)).is_some_and(passable))
}

/// Ores the bot has walked to that were not there (anti-xray fakes): after this many the run
/// stops looking through walls (`--xray` is switched off for the run).
pub const XRAY_FAKE_LIMIT: u32 = 3;

/// Minable blocks of `names` around `from`: the nearest ones overall and the nearest open ones;
/// `safe` is the dig rules, as a question that may be cached. With `xray` ores count without an
/// open face too (they are still reached only through `safe` digging).
pub fn targets_with(
    view: &View,
    safe: &dyn Fn(BlockPos) -> bool,
    from: Cell,
    names: &[&str],
    banned: &HashSet<BlockPos>,
    xray: bool,
) -> Vec<BlockPos> {
    let mut out = Vec::new();
    for ring in RINGS {
        out = scan(view, safe, from, names, banned, ring, xray);
        if out.len() >= ENOUGH {
            break;
        }
    }
    out
}

fn scan(view: &View, safe: &dyn Fn(BlockPos) -> bool, from: Cell, names: &[&str], banned: &HashSet<BlockPos>, radius: i32, xray: bool) -> Vec<BlockPos> {
    let mut found: Vec<(i32, bool, BlockPos)> = Vec::new();
    for x in from.0 - radius..=from.0 + radius {
        for z in from.2 - radius..=from.2 + radius {
            for y in from.1 - DOWN..=from.1 + UP {
                let p = BlockPos::new(x, y, z);
                let Some(n) = view(p).filter(|n| names.contains(n)) else { continue };
                let open = exposed(view, p);
                if banned.contains(&p) || (is_ore(n) && !open && !xray) {
                    continue;
                }
                let d = (x - from.0).abs() + (z - from.2).abs() + 2 * (y - from.1).abs();
                found.push((d, open, p));
            }
        }
    }
    found.sort_by_key(|f| (f.0, f.2.x, f.2.y, f.2.z));
    // the dig rules look at many blocks: only until enough have passed
    let allowed = |f: &&(i32, bool, BlockPos)| safe(f.2);
    let open: Vec<_> = found.iter().filter(|f| f.1).filter(allowed).take(KEEP).collect();
    // exposed stone near by (a cliff, a cave wall) is mined instead of digging down for it
    if open.first().is_some_and(|f| f.0 <= OPEN_NEAR) {
        return open.into_iter().map(|f| f.2).collect();
    }
    let any = found.iter().filter(allowed).take(KEEP);
    let mut out: Vec<BlockPos> = open.into_iter().chain(any).map(|f| f.2).collect();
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
    for &t in targets.iter().filter(|t| exposed(view, **t)).take(RAYCAST_TARGETS) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell as Counter;

    fn flat(p: BlockPos) -> Option<&'static str> {
        Some(match p.y {
            y if y >= 64 => "air",
            63 => "grass_block",
            60..=62 => "dirt",
            _ => "stone",
        })
    }

    #[test]
    fn finding_stone_from_the_surface_scans_a_near_ring_not_the_whole_radius() {
        let looks = Counter::new(0u64);
        let view = |p: BlockPos| {
            looks.set(looks.get() + 1);
            flat(p)
        };
        let found = targets_with(&view, &|_| true, (0, 64, 0), &["stone"], &HashSet::new(), false);
        assert!(!found.is_empty());
        // the whole radius is 81 x 81 x 33 = 216k cells; the near ring is 21 x 21 x 33 = 14.5k (plus 6 lookups per stone for the open check)
        assert!(looks.get() < 80_000, "{} looks", looks.get());
    }

    #[test]
    fn exposed_stone_near_by_is_preferred_to_closer_buried_stone() {
        // a cliff face of stone at x = 8 above the grass; buried stone right below the feet
        let world = |p: BlockPos| {
            if p.x >= 8 && p.y >= 64 && p.y < 70 && p.z.abs() < 5 {
                return Some("stone");
            }
            flat(p)
        };
        let found = targets_with(&world, &|_| true, (0, 64, 0), &["stone"], &HashSet::new(), false);
        assert!(!found.is_empty());
        assert!(found.iter().all(|p| p.y >= 64), "{found:?}");
    }

    #[test]
    fn a_buried_ore_is_a_target_only_with_xray() {
        // iron ore two blocks down inside the stone, no face open to it
        let ore = BlockPos::new(2, 60, 2);
        let world = |p: BlockPos| if p == ore { Some("iron_ore") } else { flat(p) };
        let off = targets_with(&world, &|_| true, (0, 64, 0), &["iron_ore"], &HashSet::new(), false);
        assert!(!off.contains(&ore), "no x-ray: a buried ore is not a target");
        let on = targets_with(&world, &|_| true, (0, 64, 0), &["iron_ore"], &HashSet::new(), true);
        assert!(on.contains(&ore), "x-ray: the buried ore is a target: {on:?}");
    }
}
