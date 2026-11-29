//! Putting armor on, throwing things away, and reading the clock: what the loop's `Body` asks
//! of the player beyond mining and crafting.

use super::click::{container_click, Click};
use super::error::{fail, Result};
use super::ids;
use super::session::Hands;
use crate::survival::run::gear_pick::{armor_to_wear, SLOTS};
use crate::survival::plan::Inventory;
use std::time::Duration;

/// Where the armor slots of the player window start (helmet, chest, legs, boots).
const ARMOR_START: usize = 5;
/// Ticks of the day when hostile mobs spawn on the surface (12542 to 23459 in 1.21).
pub fn night(day_time: i64) -> bool {
    (12542..=23459).contains(&day_time.rem_euclid(24000))
}

/// What the bot carries, as an inventory.
pub fn carried(hands: &Hands) -> Inventory {
    let mut out = Inventory::default();
    for stack in hands.inv.player.slots[9..45].iter().flatten() {
        out.add(hands.item_name(stack.item), stack.count.max(0) as u32, None);
    }
    out
}

impl Hands {
    pub fn is_night(&self) -> bool {
        self.day_time.is_some_and(night)
    }

    /// Shift-click the best armor pieces carried into the armor slots that are still empty.
    /// Returns the pieces put on.
    pub fn wear_best(&mut self) -> Result<Vec<String>> {
        self.apply();
        let carried = carried(self);
        let mut worn = Vec::new();
        for piece in armor_to_wear(&carried) {
            let Some(i) = SLOTS.iter().position(|s| piece.ends_with(s)) else { continue };
            if self.inv.player.slots[ARMOR_START + i].is_some() {
                continue;
            }
            let id = self.item_id(&piece)?;
            let Some(slot) = (9..45).find(|&s| self.inv.player.slots[s].is_some_and(|x| x.item == id)) else { continue };
            self.click(slot, Click::Shift)?;
            worn.push(piece);
        }
        Ok(worn)
    }

    /// The item on the head, if any.
    pub fn head_item(&self) -> Option<&'static str> {
        self.inv.player.slots[ARMOR_START].map(|s| self.item_name(s.item))
    }

    /// Put one `item` carried on the head (a carved pumpkin): shift-click, if the slot is free.
    pub fn wear_head(&mut self, item: &str) -> Result<bool> {
        self.apply();
        if self.inv.player.slots[ARMOR_START].is_some() {
            return Ok(false);
        }
        let id = self.item_id(item)?;
        let Some(slot) = (9..45).find(|&s| self.inv.player.slots[s].is_some_and(|x| x.item == id)) else { return Ok(false) };
        self.click(slot, Click::Shift)?;
        Ok(true)
    }

    fn click_outside(&mut self, click: Click) -> Result<()> {
        let claim = self.item_id("barrier")?;
        let seen = self.inv.cursor_reports;
        let b = container_click(0, self.inv.state_id, -999, click, claim);
        self.client.conn.send(ids::SB_CONTAINER_CLICK, b.as_slice())?;
        if !self.wait(Duration::from_secs(5), |h| h.inv.cursor_reports > seen)? {
            return fail("the server did not answer the drop");
        }
        Ok(())
    }

    /// Throw `count` of `item` away (whole stacks first); they land in front of the bot.
    pub fn toss(&mut self, item: &str, count: u32) -> Result<u32> {
        let id = self.item_id(item)?;
        let mut left = count as i32;
        while left > 0 {
            self.apply();
            let Some(slot) = (9..45).find(|&s| self.inv.player.slots[s].is_some_and(|x| x.item == id)) else { break };
            let have = self.inv.player.slots[slot].map_or(0, |s| s.count);
            self.click(slot, Click::Left)?;
            // an outside click drops the cursor stack (Left: all of it, Right: one)
            let (click, times) = if have <= left { (Click::Left, 1) } else { (Click::Right, left) };
            for _ in 0..times {
                self.click_outside(click)?;
            }
            left -= if have <= left { have } else { left };
            // what is left of a split stack goes back
            if self.inv.carried.is_some() {
                self.click(slot, Click::Left)?;
            }
        }
        Ok((count as i32 - left.max(0)) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::night;

    #[test]
    fn night_falls_late_in_the_day_and_wraps() {
        assert!(!night(6000) && !night(12000) && night(13000) && night(18000) && !night(23999));
        assert!(night(24000 * 5 + 14000) && !night(24000 * 5 + 1000));
    }
}
