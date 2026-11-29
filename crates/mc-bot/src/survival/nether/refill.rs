//! Filling buckets again from sources in the world, remembering which ones were used up.

use super::body::NetherBody;
use super::lava::{plan_fluid_scoop, Scoop, SPREAD_OVERWORLD};
use super::run;
use super::travel::{travel, Guard};
use super::world::{is, View};
use crate::survival::act::error::{fail, Result};
use crate::world::BlockPos;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fluid {
    Lava,
    Water,
}

impl Fluid {
    pub fn block(self) -> &'static str {
        match self {
            Fluid::Lava => "lava",
            Fluid::Water => "water",
        }
    }

    pub fn bucket(self) -> &'static str {
        match self {
            Fluid::Lava => "lava_bucket",
            Fluid::Water => "water_bucket",
        }
    }
}

/// Most sources remembered per fluid.
const MAX_KNOWN: usize = 4096;

fn is_source(v: &dyn View, fluid: Fluid, p: BlockPos) -> bool {
    is(v, p, fluid.block()) && v.fluid_level(p) == Some(0)
}

#[derive(Debug, Default)]
pub struct SourceBook {
    lava: Vec<BlockPos>,
    water: Vec<BlockPos>,
    /// Lava sources already emptied; never planned again even if a stale view shows them.
    pub drained: HashSet<BlockPos>,
}

impl SourceBook {
    fn list(&mut self, fluid: Fluid) -> &mut Vec<BlockPos> {
        match fluid {
            Fluid::Lava => &mut self.lava,
            Fluid::Water => &mut self.water,
        }
    }

    pub fn known(&self, fluid: Fluid) -> &[BlockPos] {
        match fluid {
            Fluid::Lava => &self.lava,
            Fluid::Water => &self.water,
        }
    }

    /// Remember those of `seen` that are source blocks of `fluid`.
    pub fn note(&mut self, v: &dyn View, fluid: Fluid, seen: &[BlockPos]) {
        for &p in seen {
            let new = is_source(v, fluid, p) && !self.drained.contains(&p);
            let list = self.list(fluid);
            if new && list.len() < MAX_KNOWN && !list.contains(&p) {
                list.push(p);
            }
        }
    }

    /// A source that can be scooped safely, trying the remembered ones nearest to `from` first.
    pub fn plan(&mut self, v: &dyn View, fluid: Fluid, from: BlockPos) -> Option<Scoop> {
        let list = self.list(fluid);
        // forget sources that are loaded and no longer there
        list.retain(|&p| v.block(p).is_none() || is_source(v, fluid, p));
        list.sort_by_key(|p| (i64::from(p.x - from.x).abs() + i64::from(p.z - from.z).abs(), p.y, p.x, p.z));
        // in batches: the scoop planner looks at 64 candidates at a time
        list.chunks(64).take(8).find_map(|batch| plan_fluid_scoop(v, fluid.block(), batch, SPREAD_OVERWORLD))
    }

    /// A lava source is gone once scooped. Water is kept: an infinite pool refills itself, and
    /// a single source that does not is forgotten at the next look.
    pub fn used(&mut self, fluid: Fluid, p: BlockPos) {
        if fluid == Fluid::Lava {
            self.drained.insert(p);
            self.lava.retain(|&q| q != p);
        }
    }
}

/// Make sure a full bucket of `fluid` is carried, walking to a source and back if needed.
pub fn refill(body: &mut dyn NetherBody, book: &mut SourceBook, fluid: Fluid, guard: &mut Guard) -> Result<()> {
    if body.count(fluid.bucket()) > 0 {
        return Ok(());
    }
    if body.count("bucket") < 1 {
        return fail(format!("an empty bucket is needed to fetch {}", fluid.block()));
    }
    let seen = body.find(&[fluid.block()], 512);
    book.note(&*body, fluid, &seen);
    let back = body.cell();
    let here = BlockPos::new(back.0, back.1, back.2);
    let Some(plan) = book.plan(&*body, fluid, here) else {
        return fail(format!("no {} source can be reached safely", fluid.block()));
    };
    travel(body, plan.stand, guard)?;
    run::scoop(body, &plan, fluid.block())?;
    book.used(fluid, plan.source);
    if body.count(fluid.bucket()) < 1 {
        return fail("the bucket did not fill");
    }
    travel(body, back, guard)
}
