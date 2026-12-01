//! The loop's side of water: breath, coming up in time, and choosing how to cross.

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::moves::WaterMode;
use super::path::NEAR;
use super::safety::{at, View};
use super::water::{choose, submerged, Crossing, Water, BOAT_PLANKS, MAX_SWIM};
use crate::nav::Cell;
use std::collections::HashSet;

/// How far along the line to the goal the water is measured, block by block.
const LINE: i32 = 256;

impl<B: Body> Run<B> {
    /// Count the breath after a move that took `ticks`. The server's air reading wins over the
    /// count whenever the body has one; the count only covers the time before the first reading.
    pub(super) fn count_breath(&mut self, ticks: u32) {
        let feet = self.body.feet();
        let under = {
            let body = &self.body;
            let view: &View = &|p| body.block(p);
            submerged(view, feet)
        };
        self.breath.pass(under, ticks);
        self.sync_breath();
    }

    /// Take the body's air reading, if it has one.
    fn sync_breath(&mut self) {
        if let Some(air) = self.body.air() {
            self.breath.air = air;
        }
    }

    /// Head under water with little breath left: go up before anything else.
    pub(super) fn breathe_in_time(&mut self) -> Res<()> {
        self.sync_breath();
        let feet = self.body.feet();
        let wet = {
            let body = &self.body;
            let view: &View = &|p| body.block(p);
            submerged(view, feet)
        };
        if wet && std::env::var_os("SURVIVAL_DIAG").is_some() {
            self.say(format!("air {} ticks (server {:?}) at {feet:?}", self.breath.air, self.body.air()));
        }
        if !wet || !self.breath.low() {
            return Ok(());
        }
        self.say(format!(
            "air {} ticks: coming up from {feet:?}",
            self.breath.air
        ));
        for _ in 0..40 {
            let here = self.body.feet();
            let body = &self.body;
            let view: &View = &|p| body.block(p);
            if !submerged(view, here) {
                return Ok(());
            }
            // the shortest way to a cell with air at the head (never a deeper one)
            let way = self.plan_way(&|c| !submerged(view, c), &|_| 0, &HashSet::new(), NEAR);
            match way {
                Some(way) => {
                    for step in way {
                        self.do_move(&step)?;
                    }
                }
                // a roof over the water: build up through it
                None => {
                    let Some(item) = self.scaffold_item() else {
                        return soft("out of air and no block to build up with");
                    };
                    self.body.pillar(item)?;
                    self.count_breath(10);
                }
            }
        }
        soft("could not come up for air")
    }

    /// Width of the widest unbroken stretch of water on the straight line to (x, z), block by
    /// block, and whether that stretch runs to the end of the line or into unloaded ground.
    /// Unloaded ground that follows water counts as water (the conservative reading). A count of
    /// samples instead of blocks reads a 46 wide lake on a 100 block line as about 22.
    fn water_ahead(&self, x: i32, z: i32) -> (u32, bool) {
        let (fx, fy, fz) = self.body.feet();
        let n = (x - fx).abs().max((z - fz).abs()).clamp(1, LINE);
        let top = |cx: i32, cz: i32| {
            (fy - 3..=fy + 2).rev().find_map(|y| {
                self.body
                    .block(at((cx, y, cz)))
                    .filter(|b| *b != "air")
                    .map(|b| (y, b))
            })
        };
        let (mut run, mut best, mut best_edge) = (0u32, 0u32, false);
        for k in 1..=n {
            let (cx, cz) = (fx + (x - fx) * k / n, fz + (z - fz) * k / n);
            let (wet_here, unloaded) = match top(cx, cz) {
                Some((_, "water")) => (true, false),
                None if self.body.block(at((cx, fy, cz))).is_none() && run > 0 => (true, true),
                _ => (false, false),
            };
            if !wet_here {
                run = 0;
                continue;
            }
            run += 1;
            if run > best {
                best = run;
                best_edge = unloaded || k == n;
            }
        }
        (best, best_edge)
    }

    /// Decide how to get over the water between here and (x, z) and set the planner for it.
    /// Rows a boat itself when that is the choice. Water of under 3 blocks is left to the planner.
    pub fn cross_water(&mut self, x: i32, z: i32, near: i32) -> Res<()> {
        self.water = WaterMode::Free;
        // already in the water: the planner takes the way out; no choice to freeze on
        if self.body.block(at(self.body.feet())) == Some("water") {
            return Ok(());
        }
        let (mut width, ocean) = self.water_ahead(x, z);
        if width < 3 {
            return Ok(());
        }
        let feet = self.body.feet();
        let dist = (x - feet.0).abs() + (z - feet.2).abs();
        if ocean {
            width = width.max((dist.min(LINE * 4)) as u32);
        }
        let inv = self.body.carried();
        let planks: u32 = inv
            .items
            .iter()
            .filter(|(k, _)| k.ends_with("_planks"))
            .map(|(_, n)| *n)
            .sum();
        let carried_boat = inv
            .items
            .keys()
            .any(|k| (k.ends_with("_boat") || k == "bamboo_raft") && !k.contains("chest"));
        let table = inv.items.get("crafting_table").is_some_and(|n| *n >= 1);
        let beyond = 6;
        let want = (dist - width as i32 - beyond).max(near);
        let around = if ocean {
            None
        } else {
            self.around_length(x, z, want)
        };
        let w = Water {
            width,
            around,
            direct: width + beyond as u32,
            blocks: self.gear().scaffold,
            boat: carried_boat || (planks >= BOAT_PLANKS && table),
        };
        let pick = choose(&w);
        self.say(format!(
            "water ahead: {width} wide, detour {around:?}, {} blocks, {planks} planks, boat {}: {pick:?}",
            w.blocks, w.boat
        ));
        match pick {
            Crossing::Around => self.water = WaterMode::Never,
            Crossing::Swim => {}
            Crossing::Bridge => self.water = WaterMode::Bridge,
            Crossing::Boat => self.boat_crossing(x, z, &w)?,
        }
        Ok(())
    }

    /// Row across from the bank. The boat is launched from a dry cell with water in reach, so the
    /// bot first walks to such a bank (dry, toward the goal). A boat that fails leaves the crossing
    /// to the other ways: a bridge, or a way round when there is one, else the planner's swim.
    fn boat_crossing(&mut self, x: i32, z: i32, w: &Water) -> Res<()> {
        let fallback = |w: &Water| {
            if w.blocks >= w.width + 16 {
                WaterMode::Bridge
            } else if w.around.is_some() && w.width > MAX_SWIM {
                WaterMode::Never
            } else {
                WaterMode::Free
            }
        };
        if !can_launch(&self.body, self.body.feet()) {
            let dist = move |c: Cell| (c.0 - x).abs() + (c.2 - z).abs();
            self.water = WaterMode::Never;
            match self.go(&|b, c| can_launch(b, c), &|c| dist(c) as u32 * 10) {
                Ok(()) => {}
                Err(Fail::Soft(why)) => {
                    self.say(format!("no bank to launch a boat from ({why})"));
                    self.water = fallback(w);
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
        }
        match self.body.boat_across(x, z) {
            Ok(at) => {
                self.say(format!("rowed to {at:?}"));
                Ok(())
            }
            Err(Fail::Soft(why)) => {
                self.say(format!("no boat ({why})"));
                self.water = fallback(w);
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// The words for a failed search: water in the line, ground not loaded, or neither.
    pub(super) fn why_no_way(&self) -> String {
        let Some((x, z)) = self.toward else {
            return "no safe way found".into();
        };
        let view = |p| self.body.block(p);
        super::water::why_stuck(&view, self.body.feet(), x, z)
    }

    /// Length of the way to within `want` of (x, z) without entering water, if there is one in reach.
    fn around_length(&self, x: i32, z: i32, want: i32) -> Option<u32> {
        let mut gear = self.gear();
        gear.water = WaterMode::Never;
        gear.may_dig = false;
        let dist = move |c: Cell| (c.0 - x).abs() + (c.2 - z).abs();
        let way =
            self.plan_way_with(&gear, &|c| dist(c) <= want, &|c| dist(c) as u32 * 10, NEAR)?;
        Some(way.len() as u32)
    }
}

/// Whether a boat can be put on the water from `c`: water within 2.5 blocks horizontally, at the
/// feet's level or the two below it, with no water above it (the same cells `act::boat_sail`
/// clicks on).
pub(super) fn can_launch<B: Body>(body: &B, c: Cell) -> bool {
    let water = |x: i32, y: i32, z: i32| body.block(at((x, y, z))) == Some("water");
    (-2..=2).any(|dx| {
        (-2..=2).any(|dz| {
            f64::from(dx * dx + dz * dz).sqrt() <= 2.5
                && (c.1 - 2..=c.1).any(|y| {
                    water(c.0 + dx, y, c.2 + dz) && !water(c.0 + dx, y + 1, c.2 + dz)
                })
        })
    })
}
