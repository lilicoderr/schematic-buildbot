//! The route to a portal without a diamond pickaxe: cast all ten frame blocks where they
//! belong. A solid temporary platform rises one layer at a time around the frame, so that every
//! frame cell is a one-block pit in the ground the bot stands on (the case [`plan_cast`]
//! handles). The plan is made by playing it on an [`Overlay`] with the same sight, reach and
//! standing rules the runners use. Overworld only (water).

use super::frame::{inspect, Frame};
use super::hazard::{good_floor, safe_stand};
use super::lava::{plan_cast, CastPlan};
use super::overlay::{diggable_from, placement_from, walk_to_where, Overlay};
use super::world::{is, is_fluid, open, solid, View};
use crate::nav::Cell;
use crate::world::{BlockPos, Face};

/// The platform around the frame (u along it, w out of its front).
const U: (i32, i32) = (-2, 5);
const W: (i32, i32) = (-2, 3);
const TEMP: &str = "cobblestone";
/// The staircase runs along the front of the platform in row `W.1 + 1`; a rail one block
/// higher than each step stands outside it, and a cap closes its upper end.
const STEPS: i32 = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum CastStep {
    /// Walk safely until the feet are in this cell.
    Stand(Cell),
    /// Place a temporary block by clicking `face` of `support`.
    Place { support: BlockPos, face: Face },
    /// Cast one obsidian block (needs a full lava bucket and a full water bucket).
    Cast(CastPlan),
    /// Break a temporary block.
    Dig(BlockPos),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FramePlan {
    pub steps: Vec<CastStep>,
    /// Temporary blocks to carry if none that were dug up are picked up again.
    pub temp_blocks: i32,
    /// Lava sources used up, one per frame block.
    pub lava_buckets: i32,
}

struct Planner<'a> {
    world: Overlay<'a>,
    at: Cell,
    steps: Vec<CastStep>,
    temps: Vec<BlockPos>,
    placed: i32,
}

impl Planner<'_> {
    /// Walk to the nearest safe cell where `ok` holds; false if there is none.
    fn walk(&mut self, ok: &dyn Fn(&dyn View, Cell) -> bool) -> bool {
        let Some(path) = walk_to_where(&self.world, self.at, &|c| ok(&self.world, c)) else { return false };
        let end = path[path.len() - 1];
        if end != self.at {
            self.steps.push(CastStep::Stand(end));
            self.at = end;
        }
        true
    }

    fn try_place(&mut self, at: BlockPos) -> bool {
        // cheap first: without such a cell nearby, do not search the whole area
        let me = self.at;
        let spots: Vec<Cell> = around(at)
            .into_iter()
            .filter(|&c| (c == me || safe_stand(&self.world, c)) && placement_from(&self.world, c, at).is_some())
            .collect();
        if spots.is_empty() || !self.walk(&|_, c| spots.contains(&c)) {
            return false;
        }
        let Some((support, face)) = placement_from(&self.world, self.at, at) else { return false };
        self.steps.push(CastStep::Place { support, face });
        self.world.set(at, TEMP);
        self.temps.push(at);
        self.placed += 1;
        true
    }

    /// Place all of `wanted` (those already solid are skipped), whichever can be done first.
    fn fill(&mut self, mut wanted: Vec<BlockPos>) -> Result<(), String> {
        wanted.retain(|&p| !solid(&self.world, p));
        while !wanted.is_empty() {
            let Some(i) = (0..wanted.len()).find(|&i| self.try_place(wanted[i])) else {
                return Err(format!("no safe place to build {:?} from", wanted[0]));
            };
            wanted.remove(i);
        }
        Ok(())
    }

    /// Dig `target` from a safe cell that stays safe without it.
    fn try_dig(&mut self, target: BlockPos) -> bool {
        self.world.set(target, "air");
        let stays: Vec<Cell> = around(target).into_iter().filter(|&c| safe_stand(&self.world, c)).collect();
        self.world.set(target, TEMP);
        let spots: Vec<Cell> = stays.into_iter().filter(|&c| diggable_from(&self.world, c, target)).collect();
        let found = !spots.is_empty() && self.walk(&|_, c| spots.contains(&c));
        if found {
            self.steps.push(CastStep::Dig(target));
            self.world.set(target, "air");
            self.temps.retain(|&t| t != target);
        }
        found
    }

    fn cast(&mut self, target: BlockPos) -> Result<(), String> {
        let plan = plan_cast(&self.world, target).map_err(|e| format!("cannot cast {target:?}: {e}"))?;
        let stand = plan.stand;
        if !self.walk(&|_, c| c == stand) {
            return Err(format!("the casting stand {stand:?} cannot be reached"));
        }
        let mould = plan.mould.clone();
        for &m in &mould {
            self.world.set(m, TEMP);
            self.placed += 1;
        }
        self.steps.push(CastStep::Cast(plan));
        self.world.set(target, "obsidian");
        // the backstop would be in the way of later pours
        for m in mould {
            self.temps.push(m);
            if !self.try_dig(m) {
                return Err(format!("cannot take the backstop {m:?} away again"));
            }
        }
        Ok(())
    }

    /// Take the platform down, highest blocks first, farthest first within a height.
    fn tear_down(&mut self) -> Result<(), String> {
        while !self.temps.is_empty() {
            let me = self.at;
            let far = |p: &BlockPos| (p.x - me.0).abs() + (p.z - me.2).abs();
            let mut order = self.temps.clone();
            order.sort_by_key(|p| (-p.y, -far(p), p.x, p.z));
            if !order.into_iter().any(|p| self.try_dig(p)) {
                return Err(format!("{} temporary blocks cannot be taken down safely", self.temps.len()));
            }
        }
        Ok(())
    }
}

/// The cells from which a block could be within reach.
fn around(p: BlockPos) -> Vec<Cell> {
    let mut out = Vec::new();
    for x in -5..=5 {
        for y in -6..=4 {
            for z in -5..=5 {
                out.push((p.x + x, p.y + y, p.z + z));
            }
        }
    }
    out
}

/// The staircase blocks to have in place when layer `level` is the working surface. Rail and
/// cap are kept one block ahead, so the top step is never a ledge. This is the way down to
/// refill buckets.
fn stairs(f: &Frame, level: i32) -> Vec<BlockPos> {
    let mut out = Vec::new();
    for k in 0..STEPS {
        let u = U.0 + k;
        if level <= k {
            out.push(f.at(u, level, W.1 + 1));
        }
        out.extend((level..=level + 1).filter(|&v| v <= k + 1).map(|v| f.at(u, v, W.1 + 2)));
    }
    out.extend((level..=level + 1).filter(|&v| v <= STEPS).map(|v| f.at(U.0 + STEPS, v, W.1 + 1)));
    out
}

/// Flat solid ground and free air for the frame, the platform, the staircase and one block
/// around them, with no fluid close by.
pub fn cast_site_is_clear(v: &dyn View, f: &Frame) -> bool {
    let (us, ws) = ((U.0 - 1)..=(U.1 + 1), (W.0 - 1)..=(W.1 + 3));
    let flat = us.clone().all(|u| {
        ws.clone().all(|w| good_floor(v, f.at(u, -1, w)) && (0..=7).all(|y| open(v, f.at(u, y, w))))
    });
    let dry = ((U.0 - 4)..=(U.1 + 4)).all(|u| {
        ((W.0 - 4)..=(W.1 + 6)).all(|w| (-2..=8).all(|y| v.block(f.at(u, y, w)).is_some_and(|n| !is_fluid(n))))
    });
    flat && dry
}

/// Plan casting the frame `f` on a clear, flat, dry site, starting from the ground cell `start`.
pub fn plan_frame_cast(v: &dyn View, f: &Frame, start: Cell) -> Result<FramePlan, String> {
    if inspect(v, f).missing.len() != 10 || !cast_site_is_clear(v, f) {
        return Err("the site is not flat, empty and dry".into());
    }
    if !safe_stand(v, start) || start.1 != f.origin.y {
        return Err("start on safe ground next to the site".into());
    }
    let mut p = Planner { world: Overlay::new(v), at: start, steps: Vec::new(), temps: Vec::new(), placed: 0 };
    for level in 0..=4 {
        let targets: Vec<BlockPos> = f.obsidian().into_iter().filter(|t| t.y == f.origin.y + level).collect();
        let mut layer = Vec::new();
        // back to front, so the builder is never cut off from what is still missing
        for w in W.0..=W.1 {
            layer.extend((U.0..=U.1).map(|u| f.at(u, level, w)));
        }
        layer.retain(|c| Some(c) != targets.first());
        layer.extend(stairs(f, level));
        p.fill(layer)?;
        for (i, &t) in targets.iter().enumerate() {
            if i > 0 && is(&p.world, t, TEMP) && !p.try_dig(t) {
                return Err(format!("cannot open the mould at {t:?}"));
            }
            p.cast(t)?;
        }
    }
    p.tear_down()?;
    let ground = f.origin.y;
    if !p.walk(&|_, c| c.1 == ground) {
        return Err("no safe way down afterwards".into());
    }
    Ok(FramePlan { temp_blocks: p.placed, lava_buckets: 10, steps: p.steps })
}
