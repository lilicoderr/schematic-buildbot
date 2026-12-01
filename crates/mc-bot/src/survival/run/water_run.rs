//! The loop's side of water: breath, coming up in time, and choosing how to cross.

use super::body::{soft, Body, Res};
use super::ctx::Run;
use super::moves::WaterMode;
use super::path::NEAR;
use super::safety::{at, View};
use super::water::{choose, submerged, Crossing, Water, MAX_SWIM};
use crate::nav::Cell;
use std::collections::HashSet;

/// How far ahead the line to the goal is looked at.
const SCAN: i32 = 48;

impl<B: Body> Run<B> {
    /// Count the breath after a move that took `ticks`.
    pub(super) fn count_breath(&mut self, ticks: u32) {
        let feet = self.body.feet();
        let under = {
            let body = &self.body;
            let view: &View = &|p| body.block(p);
            submerged(view, feet)
        };
        self.breath.pass(under, ticks);
        if let Some(air) = self.body.air() {
            self.breath.air = air;
        }
    }

    /// Head under water with little breath left: go up before anything else.
    pub(super) fn breathe_in_time(&mut self) -> Res<()> {
        let feet = self.body.feet();
        let wet = {
            let body = &self.body;
            let view: &View = &|p| body.block(p);
            submerged(view, feet)
        };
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

    /// Water on the straight line to (x, z): (cells of it, whether it runs to the unloaded edge).
    fn water_ahead(&self, x: i32, z: i32) -> (u32, bool) {
        let (fx, fy, fz) = self.body.feet();
        let n = (x - fx).abs().max((z - fz).abs()).clamp(1, SCAN);
        let top = |cx: i32, cz: i32| {
            (fy - 3..=fy + 2).rev().find_map(|y| {
                self.body
                    .block(at((cx, y, cz)))
                    .filter(|b| *b != "air")
                    .map(|b| (y, b))
            })
        };
        let (mut wet, mut edge) = (0, false);
        for k in 1..=n {
            let (cx, cz) = (fx + (x - fx) * k / n, fz + (z - fz) * k / n);
            match top(cx, cz) {
                Some((_, "water")) => {
                    wet += 1;
                    edge = k == n;
                }
                None if self.body.block(at((cx, fy, cz))).is_none() => edge = wet > 0,
                _ => edge = false,
            }
        }
        (wet, edge)
    }

    /// Decide how to get over the water between here and (x, z) and set the planner for it.
    /// Rows a boat itself when that is the choice. Water of under 3 blocks is left to the planner.
    pub fn cross_water(&mut self, x: i32, z: i32, near: i32) -> Res<()> {
        self.water = WaterMode::Free;
        let (mut width, ocean) = self.water_ahead(x, z);
        if width < 3 {
            return Ok(());
        }
        let feet = self.body.feet();
        let dist = (x - feet.0).abs() + (z - feet.2).abs();
        if ocean {
            width = width.max((dist.min(SCAN * 4)) as u32);
        }
        let inv = self.body.carried();
        let planks: u32 = inv
            .items
            .iter()
            .filter(|(k, _)| k.ends_with("_planks"))
            .map(|(_, n)| *n)
            .sum();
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
            planks,
        };
        let pick = choose(&w);
        self.say(format!(
            "water ahead: {width} wide, detour {around:?}, {} blocks, {planks} planks: {pick:?}",
            w.blocks
        ));
        match pick {
            Crossing::Around => self.water = WaterMode::Never,
            Crossing::Swim => {}
            Crossing::Bridge => self.water = WaterMode::Bridge,
            Crossing::Boat => match self.body.boat_across(x, z) {
                Ok(at) => self.say(format!("rowed to {at:?}")),
                Err(super::body::Fail::Soft(why)) => {
                    self.say(format!("no boat ({why})"));
                    self.water = if w.blocks >= w.width + 16 {
                        WaterMode::Bridge
                    } else if w.width > MAX_SWIM {
                        // too wide to swim: no boat and no blocks means going round, never through
                        WaterMode::Never
                    } else {
                        WaterMode::Free
                    };
                }
                Err(e) => return Err(e),
            },
        }
        Ok(())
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
