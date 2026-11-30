//! Lava: where it could flow, scooping a source with a bucket, and casting one obsidian block
//! inside a closed mould. The bot never stands where lava can reach.

use super::hazard::{at, pos, safe_stand, ALL_FACES};
use super::world::{is, open, solid, View};
use crate::nav::{cell_feet, Cell};
use crate::world::{eye_to_box, BlockPos, Face, Vec3, EYE_HEIGHT};
use std::collections::{HashSet, VecDeque};

/// How far lava spreads sideways from a source or from where a fall lands.
pub const SPREAD_OVERWORLD: i32 = 3;
pub const SPREAD_NETHER: i32 = 7;
const MAX_FLOOD: usize = 4096;
const MAX_FALL: i32 = 16;
const REACH: f64 = 4.5;

/// What lava turns into when water touches it from above or the side (vanilla `LiquidBlock`):
/// a source (level 0) becomes obsidian, flowing lava becomes cobblestone. Water that touches the
/// lava from below does nothing.
pub fn water_meets_lava(lava_level: Option<u8>) -> &'static str {
    if lava_level == Some(0) { "obsidian" } else { "cobblestone" }
}

/// What a water bucket emptied into a cell leaves there. A lava cell is replaceable:
/// the water source takes its place and no reaction happens (the lava is just gone), so a cast
/// pours the water onto the lava, never into it. In the Nether the water evaporates (`None`).
pub fn water_bucket_into(nether: bool) -> Option<&'static str> {
    (!nether).then_some("water")
}

/// Every cell lava starting in `from` could occupy (a superset of the vanilla flow; unknown
/// cells count as open).
pub fn lava_reach(v: &dyn View, from: &[BlockPos], spread: i32) -> HashSet<BlockPos> {
    let mut seen: HashSet<BlockPos> = from.iter().copied().collect();
    let mut queue: VecDeque<(BlockPos, i32, i32)> = from.iter().map(|&p| (p, spread, 0)).collect();
    let flows = |p: BlockPos| v.block(p).is_none() || open(v, p) || is(v, p, "lava");
    while let Some((p, left, fallen)) = queue.pop_front() {
        if seen.len() >= MAX_FLOOD {
            break;
        }
        let below = p.below();
        let mut next = Vec::new();
        if flows(below) && fallen < MAX_FALL {
            next.push((below, spread, fallen + 1));
        }
        if left > 0 {
            next.extend(Face::HORIZONTAL.iter().map(|&f| (p.offset(f), left - 1, fallen)).filter(|n| flows(n.0)));
        }
        for n in next {
            if seen.insert(n.0) {
                queue.push_back(n);
            }
        }
    }
    seen
}

pub fn eye(c: Cell) -> Vec3 {
    let f = cell_feet(c);
    Vec3::new(f.x, f.y + EYE_HEIGHT, f.z)
}

/// Nothing solid on the segment from `from` to `to`, ignoring the cell `target`.
pub fn clear_ray(v: &dyn View, from: Vec3, to: Vec3, target: BlockPos) -> bool {
    let steps = (from.dist(to) / 0.05).ceil().max(1.0) as u32;
    (0..steps).all(|i| {
        let f = f64::from(i) / f64::from(steps);
        let lerp = |a: f64, b: f64| (a + (b - a) * f).floor() as i32;
        let p = BlockPos::new(lerp(from.x, to.x), lerp(from.y, to.y), lerp(from.z, to.z));
        p == target || v.block(p).is_some() && !solid(v, p)
    })
}

/// The middle of `face` of `block`, if the eye in `c` sees that face within reach.
pub fn face_aim(v: &dyn View, c: Cell, block: BlockPos, face: Face) -> Option<Vec3> {
    face_aim_from(v, cell_feet(c), block, face)
}

/// [`face_aim`] for feet anywhere, e.g. at the edge of a block.
pub fn face_aim_from(v: &dyn View, feet: Vec3, block: BlockPos, face: Face) -> Option<Vec3> {
    let (dx, dy, dz) = face.offset();
    let m = block.center();
    let point = Vec3::new(m.x + 0.5 * f64::from(dx), m.y + 0.5 * f64::from(dy), m.z + 0.5 * f64::from(dz));
    let e = Vec3::new(feet.x, feet.y + EYE_HEIGHT, feet.z);
    let toward = (e.x - point.x) * f64::from(dx) + (e.y - point.y) * f64::from(dy) + (e.z - point.z) * f64::from(dz);
    let seen = toward > 0.0 && eye_to_box(feet, block) <= REACH && clear_ray(v, e, point, block);
    seen.then_some(point)
}

/// The point to look at to fill a bucket from the source at `p`.
pub fn fluid_aim(v: &dyn View, c: Cell, p: BlockPos) -> Option<Vec3> {
    let point = Vec3::new(f64::from(p.x) + 0.5, f64::from(p.y) + 0.8, f64::from(p.z) + 0.5);
    let seen = eye_to_box(cell_feet(c), p) <= REACH && clear_ray(v, eye(c), point, p);
    seen.then_some(point)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scoop {
    pub source: BlockPos,
    pub stand: Cell,
    pub aim: Vec3,
}

/// A source block and a safe cell to fill a bucket from: the feet are above the lava level,
/// no lava within one block, and outside everything the visible lava could flood.
pub fn plan_scoop(v: &dyn View, sources: &[BlockPos], spread: i32) -> Option<Scoop> {
    plan_fluid_scoop(v, "lava", sources, spread)
}

/// [`plan_scoop`] for any fluid; the same standing rules apply to water.
pub fn plan_fluid_scoop(v: &dyn View, fluid: &str, sources: &[BlockPos], spread: i32) -> Option<Scoop> {
    let sources: Vec<BlockPos> =
        sources.iter().copied().filter(|&p| is(v, p, fluid) && v.fluid_level(p) == Some(0)).take(64).collect();
    for &source in &sources {
        let reach = lava_reach(v, &[source], spread);
        for r in 2..=4i32 {
            for dx in -r..=r {
                for dz in -r..=r {
                    for dy in 1..=3 {
                        let stand = (source.x + dx, source.y + dy, source.z + dz);
                        let feet = pos(stand);
                        if dx.abs().max(dz.abs()) != r || !safe_stand(v, stand) {
                            continue;
                        }
                        if reach.contains(&feet) || reach.contains(&feet.below()) {
                            continue;
                        }
                        if let Some(aim) = fluid_aim(v, stand, source) {
                            return Some(Scoop { source, stand, aim });
                        }
                    }
                }
            }
        }
    }
    None
}

/// One click with a bucket: look at `aim`, which lies on `face` of `block`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Click {
    pub block: BlockPos,
    pub face: Face,
    pub aim: Vec3,
}

/// Casting one obsidian block at `target`.
#[derive(Debug, Clone, PartialEq)]
pub struct CastPlan {
    pub target: BlockPos,
    /// Blocks to place first, in this order, so the lava cannot get out.
    pub mould: Vec<BlockPos>,
    pub stand: Cell,
    /// Empty the lava bucket here: the lava lands in `target`.
    pub pour_lava: Click,
    /// Empty the water bucket here: the water lands right above `target`.
    pub pour_water: Click,
}

fn click(v: &dyn View, stand: Cell, block: BlockPos, face: Face) -> Option<Click> {
    face_aim(v, stand, block, face).map(|aim| Click { block, face, aim })
}

/// The view with the mould blocks already in place.
struct With<'a>(&'a dyn View, &'a [BlockPos]);

impl View for With<'_> {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        if self.1.contains(&p) { Some("cobblestone") } else { self.0.block(p) }
    }
    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        if self.1.contains(&p) { None } else { self.0.fluid_level(p) }
    }
}

/// A mould (floor and four walls around `target`, plus a backstop one block up on the far side
/// to pour water against) and a stand at least two blocks away and one block higher.
pub fn plan_cast(v: &dyn View, target: BlockPos) -> Result<CastPlan, &'static str> {
    if v.block(target).is_none() || !open(v, target) || !open(v, at(target, 0, 1, 0)) {
        return Err("the target and the cell above it must be free");
    }
    let near_water = ALL_FACES.iter().any(|&f| is(v, target.offset(f), "water"));
    if near_water {
        return Err("water already touches the target");
    }
    for far in Face::HORIZONTAL {
        let near = far.opposite();
        let mut wanted = vec![target.below()];
        wanted.extend(Face::HORIZONTAL.iter().map(|&f| target.offset(f)));
        wanted.push(target.offset(far).offset(Face::Up));
        if wanted.iter().any(|&p| !solid(v, p) && !open(v, p)) {
            return Err("fluid or unknown blocks around the target");
        }
        let mould: Vec<BlockPos> = wanted.into_iter().filter(|&p| !solid(v, p)).collect();
        let built = With(v, &mould);
        for (dist, up) in [(2, 1), (2, 2), (3, 1), (3, 2), (3, 3), (4, 2), (4, 3)] {
            let mut s = at(target, 0, up, 0);
            for _ in 0..dist {
                s = s.offset(near);
            }
            let stand = (s.x, s.y, s.z);
            if !safe_stand(&built, stand) {
                continue;
            }
            let lava = click(&built, stand, target.offset(far), near);
            let water = click(&built, stand, target.offset(far).offset(Face::Up), near);
            if let (Some(pour_lava), Some(pour_water)) = (lava, water) {
                return Ok(CastPlan { target, mould, stand, pour_lava, pour_water });
            }
        }
    }
    Err("no safe standing place sees into the mould (a platform would be needed)")
}

#[cfg(test)]
mod rule_tests {
    use super::*;

    #[test]
    fn water_makes_obsidian_of_a_lava_source_and_cobblestone_of_flowing_lava() {
        assert_eq!(water_meets_lava(Some(0)), "obsidian");
        for level in 1..=7 {
            assert_eq!(water_meets_lava(Some(level)), "cobblestone");
        }
        // a falling column of lava (flowing, no level known) is not a source either
        assert_eq!(water_meets_lava(None), "cobblestone");
    }

    #[test]
    fn a_water_bucket_emptied_into_lava_replaces_it_and_evaporates_in_the_nether() {
        assert_eq!(water_bucket_into(false), Some("water"));
        assert_eq!(water_bucket_into(true), None);
    }
}
