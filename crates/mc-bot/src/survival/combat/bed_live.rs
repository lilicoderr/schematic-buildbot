//! The live side of the bed strike: lay a bed, click it. **Not live-tested.**
use super::fighter::Fighter;
use super::sight::eye;
use crate::survival::act::error::Result;
use crate::survival::act::place::cursor;
use crate::survival::act::session::Hands;
use crate::world::{look_at, BlockPos, Face};

pub const COLOURS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];

fn name(c: &str) -> String {
    format!("{c}_bed")
}

/// Beds in the pack, whatever the colour.
pub fn bed_count(h: &Hands) -> i32 {
    COLOURS.iter().map(|c| h.count_of(&name(c))).sum()
}

impl Fighter {
    /// Lay a bed with its foot on the block `at` (on top of the block below it).
    pub fn lay_bed(&mut self, at: BlockPos) -> Result<()> {
        self.lower_shield()?;
        if let Some(item) = COLOURS.iter().map(|c| name(c)).find(|n| self.hands.count_of(n) > 0) {
            if let Err(e) = self.hands.place_block_within(&item, at, super::kit::PLACE_WAIT) {
                self.hands.alive()?;
                if self.trace {
                    eprintln!("bed: lay {at:?}: {e}");
                }
            }
        }
        self.body = super::body::Body::at(self.hands.client.feet);
        Ok(())
    }

    /// Click the bed at `at` from the top face (in the End it explodes).
    pub fn click_bed(&mut self, at: BlockPos) -> Result<()> {
        self.lower_shield()?;
        let target = at.center();
        let (yaw, pitch) = look_at(eye(self.body.feet), target);
        self.hands.client.yaw = yaw;
        self.hands.client.pitch = pitch;
        self.hands.client.send_pos_look(self.body.on_ground)?;
        self.hands.client.use_item_on(at, Face::Up, cursor(at, target))?;
        self.hands.tick()?;
        self.body = super::body::Body::at(self.hands.client.feet);
        Ok(())
    }
}
