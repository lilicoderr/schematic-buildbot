//! What the stronghold runners need from a body, and its live implementation on top of the
//! survival hands. Walking, digging and clicking reuse the Nether body; the rest is eyes.

use super::eyes::EYE;
use crate::nav::Cell;
use crate::survival::act::eat::use_item_packet;
use crate::survival::act::error::{fail, Result};
use crate::survival::act::{ids, Hands};
use crate::survival::nether::body::NetherBody;
use crate::survival::nether::world::View;
use crate::world::{BlockPos, Face, Vec3};
use std::time::Duration;

/// Horizontal blocks of flight that give a direction.
pub const LEG: f64 = 6.0;
/// Ticks an eye is followed at most (about a second and a half).
const FOLLOW_TICKS: u32 = 30;

pub trait StrongBody: View {
    fn cell(&self) -> Cell;
    fn feet(&self) -> Vec3;
    fn count(&self, item: &str) -> i32;
    /// Walk a route of neighbouring cells that starts at the current cell.
    fn walk(&mut self, route: &[Cell]) -> Result<()>;
    /// Break the block at `at` from where the bot is.
    fn dig(&mut self, at: BlockPos) -> Result<()>;
    /// Craft `times` eyes of ender (the powder and pearls are carried).
    fn craft_eyes(&mut self, times: i32) -> Result<i32>;
    /// Turn blaze rods into powder, `times` crafts of two each.
    fn craft_powder(&mut self, times: i32) -> Result<i32>;
    /// Throw one eye and return every position it was seen at during its first moments.
    fn throw_eye(&mut self) -> Result<Vec<Vec3>>;
    /// Pick up eyes that dropped near the bot; how many were gained.
    fn collect_eyes(&mut self) -> Result<i32>;
    /// Click `face` of `block` at `aim` holding `item`.
    fn use_on(&mut self, item: &str, block: BlockPos, face: Face, aim: Vec3) -> Result<()>;
    /// Loaded blocks of these names around the bot, nearest first.
    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos>;
    /// Whether the end portal frame at `at` holds an eye (`None` if it is not a loaded frame).
    fn frame_eye(&self, at: BlockPos) -> Option<bool>;
    /// Time of day in ticks, if the server has sent it.
    fn day_time(&self) -> Option<i64>;
    /// Let `ticks` game ticks pass.
    fn pass(&mut self, ticks: u32) -> Result<()>;
    /// Walk toward `goal` in safe legs (the loaded chunks decide how far each goes).
    fn travel(&mut self, goal: Cell, within: i32) -> Result<()>;
}

impl StrongBody for Hands {
    fn cell(&self) -> Cell {
        Hands::cell(self)
    }

    fn feet(&self) -> Vec3 {
        self.client.feet
    }

    fn count(&self, item: &str) -> i32 {
        self.count_of(item)
    }

    fn walk(&mut self, route: &[Cell]) -> Result<()> {
        NetherBody::walk(self, route)
    }

    fn dig(&mut self, at: BlockPos) -> Result<()> {
        NetherBody::dig(self, at)
    }

    fn craft_eyes(&mut self, times: i32) -> Result<i32> {
        self.craft_inventory(&[&["blaze_powder", "ender_pearl"]], EYE, times)
    }

    fn craft_powder(&mut self, times: i32) -> Result<i32> {
        self.craft_inventory(&[&["blaze_rod"]], "blaze_powder", times)
    }

    fn throw_eye(&mut self) -> Result<Vec<Vec3>> {
        self.apply();
        let before = self.eyes.flights.keys().max().copied().unwrap_or(-1);
        let held = self.count_of(EYE);
        if held == 0 {
            return fail("no eye of ender to throw");
        }
        self.equip(EYE)?;
        self.client.seq += 1;
        let b = use_item_packet(self.client.seq, self.client.yaw, self.client.pitch);
        self.client.conn.send(ids::SB_USE_ITEM, b.as_slice())?;
        let mut mine = None;
        for _ in 0..FOLLOW_TICKS {
            self.tick()?;
            if mine.is_none() {
                mine = self.eyes.flights.keys().filter(|&&e| e > before).max().copied();
            }
            let far = mine.and_then(|e| self.eyes.flights.get(&e)).is_some_and(|f| f.first().zip(f.last()).is_some_and(|(a, z)| (z.x - a.x).hypot(z.z - a.z) >= LEG));
            if far {
                break;
            }
        }
        let Some(eid) = mine else { return fail("the thrown eye never appeared") };
        Ok(self.eyes.flights[&eid].clone())
    }

    fn collect_eyes(&mut self) -> Result<i32> {
        let id = self.item_id(EYE)?;
        // the eye hovers a moment, then falls: give it time
        self.idle(Duration::from_millis(1500))?;
        self.eyes.flights.clear();
        self.eyes.gone.clear();
        self.collect(&[id], 32.0, Duration::from_secs(12))
    }

    fn use_on(&mut self, item: &str, block: BlockPos, face: Face, aim: Vec3) -> Result<()> {
        NetherBody::use_on(self, item, block, face, aim)
    }

    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos> {
        NetherBody::find(self, names, limit)
    }

    fn frame_eye(&self, at: BlockPos) -> Option<bool> {
        let tables = self.client.ver.tables;
        let state = self.client.chunks.state(at)?;
        if tables.block_of_state(state)? != "end_portal_frame" {
            return None;
        }
        let first = tables.blocks.iter().find(|b| b.0 == "end_portal_frame")?.1;
        // properties: eye (true first), then facing; four facings per eye value
        Some(state - first < 4)
    }

    fn day_time(&self) -> Option<i64> {
        self.day_time
    }

    fn pass(&mut self, ticks: u32) -> Result<()> {
        for _ in 0..ticks {
            self.tick()?;
        }
        Ok(())
    }

    fn travel(&mut self, goal: Cell, within: i32) -> Result<()> {
        let near = move |c: Cell| (c.0 - goal.0).abs().max((c.2 - goal.2).abs()) <= within;
        crate::survival::nether::travel::travel_until(self, goal, &near, &mut crate::survival::nether::travel::no_guard)
    }
}
