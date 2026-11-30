//! Beds for the night: lay one on the floor, lie in it, get up. Only in the Overworld (a bed
//! explodes elsewhere; the caller checks the dimension). **Not live-tested.**
//!
//! Vanilla 1.21.1: a bed is placed with its foot on the clicked cell and its head one cell in the
//! direction the player faces (yaw). The yaw for a cardinal direction: south 0, west 90, north
//! 180, east -90 (degrees, the same convention `look_at` uses).

use super::error::{fail, Result};
use super::place::cursor;
use super::session::Hands;
use super::terrain::is_passable;
use crate::world::{BlockPos, Face};
use std::time::Duration;

/// The yaw (degrees) that makes the player face the cardinal step `(dx, dz)`.
pub fn facing_yaw((dx, dz): (i32, i32)) -> f32 {
    // `0.0 - x` rather than `-x`: a negated zero would give -180 instead of 180 for north
    (0.0 - dx as f32).atan2(dz as f32).to_degrees()
}

impl Hands {
    /// Turn the head to `yaw` and look down (the head cell of a bed comes from the yaw).
    fn face_yaw(&mut self, yaw: f32) -> Result<()> {
        self.client.yaw = yaw;
        self.client.pitch = 45.0;
        self.client.send_pos_look(true)?;
        self.tick()
    }

    /// Place `item` (a bed) with its foot on `foot` and its head on `foot` + `toward`, on the
    /// floor below both cells. Fails softly when a cell is taken or no face is in sight.
    pub fn place_bed(&mut self, item: &str, foot: BlockPos, toward: (i32, i32)) -> Result<()> {
        let head = BlockPos::new(foot.x + toward.0, foot.y, foot.z + toward.1);
        let free = |h: &Self, p: BlockPos| h.block_name(p).is_some_and(is_passable);
        if !free(self, foot) || !free(self, head) || self.in_body_cell(foot) || self.in_body_cell(head) {
            return fail(format!("no two free cells for a bed at {foot:?}"));
        }
        let floor = foot.below();
        if !self.is_solid(floor) || !self.is_solid(head.below()) {
            return fail(format!("no floor under the bed at {foot:?}"));
        }
        let Some((seen, point)) = self.sight_from(self.client.feet, floor) else {
            return fail(format!("the floor under {foot:?} is hidden"));
        };
        if seen != Face::Up {
            return fail(format!("the floor under {foot:?} is not seen from above"));
        }
        self.equip(item)?;
        let before = self.count_of(item);
        self.face_yaw(facing_yaw(toward))?;
        self.client.use_item_on(floor, Face::Up, cursor(floor, point))?;
        let done = self.wait(Duration::from_secs(3), |h| h.block_name(foot) == Some(item) && h.count_of(item) < before)?;
        self.apply();
        if !done {
            return fail(format!("the server did not place {item} at {foot:?} (now {:?})", self.block_name(foot)));
        }
        self.placed.insert(foot);
        self.placed.insert(head);
        Ok(())
    }

    /// Right-click the bed at `at` without sneaking (sneaking would place the item instead).
    /// The server answers with the sleep (or a refusal, which only shows in the time).
    pub fn click_bed_to_sleep(&mut self, at: BlockPos) -> Result<()> {
        let Some((seen, point)) = self.sight_from(self.client.feet, at) else {
            return fail(format!("the bed at {at:?} is hidden"));
        };
        self.look(point)?;
        self.client.use_item_on(at, seen, cursor(at, point))?;
        self.tick()
    }

    /// Get up out of the bed.
    pub fn leave_bed(&mut self) -> Result<()> {
        self.client.leave_bed()?;
        self.tick()
    }

    fn in_body_cell(&self, p: BlockPos) -> bool {
        let f = self.client.feet;
        let over = |v: f64, c: i32| v + 0.3 > f64::from(c) && v - 0.3 < f64::from(c) + 1.0;
        over(f.x, p.x) && over(f.z, p.z) && f.y + 1.8 > f64::from(p.y) && f.y < f64::from(p.y) + 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::facing_yaw;

    #[test]
    fn the_yaw_of_each_cardinal_step_is_the_vanilla_one() {
        assert_eq!(facing_yaw((0, 1)).round() as i32, 0);
        assert_eq!(facing_yaw((-1, 0)).round() as i32, 90);
        assert_eq!(facing_yaw((0, -1)).round() as i32, 180);
        assert_eq!(facing_yaw((1, 0)).round() as i32, -90);
    }
}
