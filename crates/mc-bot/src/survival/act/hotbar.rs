//! Choosing what the bot holds.

use super::click::Click;
use super::dig_time::best_tool;
use super::error::{fail, Result};
use super::ids;
use super::inventory::HOTBAR_START;
use super::session::Hands;
use super::tables;

impl Hands {
    /// Select hotbar slot 0..9.
    pub fn select(&mut self, hotbar: usize) -> Result<()> {
        if hotbar > 8 {
            return fail("hotbar slots are 0..9");
        }
        if self.inv.selected != hotbar {
            self.client.conn.send(ids::SB_SET_CARRIED_ITEM, &(hotbar as i16).to_be_bytes())?;
            self.inv.selected = hotbar;
        }
        Ok(())
    }

    /// Hold the stack in player slot `slot` (9..45), moving it to the hotbar if needed.
    pub fn hold_slot(&mut self, slot: usize) -> Result<()> {
        if slot >= HOTBAR_START {
            return self.select(slot - HOTBAR_START);
        }
        if self.inv.open.is_some() {
            return fail("close the container before reorganising the hotbar");
        }
        let hotbar = (0..9).find(|i| self.inv.player.slots[HOTBAR_START + i].is_none()).unwrap_or(8);
        self.click(slot, Click::Swap(hotbar as u8))?;
        self.select(hotbar)
    }

    /// Hold `name`.
    pub fn equip(&mut self, name: &str) -> Result<()> {
        let id = self.item_id(name)?;
        if self.inv.held().is_some_and(|s| s.item == id) {
            return Ok(());
        }
        // the hotbar first, so nothing has to move
        let found = (HOTBAR_START..45).chain(9..HOTBAR_START).find(|&i| self.inv.player.slots[i].is_some_and(|s| s.item == id));
        match found {
            Some(slot) => self.hold_slot(slot),
            None => fail(format!("no {name} in the inventory")),
        }
    }

    /// Hold the best thing for breaking `block`; returns its item name ("air": a bare hand).
    pub fn equip_for(&mut self, block: &str) -> Result<&'static str> {
        let held = self.inv.held().map_or("air", |s| self.item_name(s.item));
        // the held stack first, so a tie changes nothing
        let mut options = vec![(held, HOTBAR_START + self.inv.selected)];
        for i in 9..45 {
            options.push((self.inv.player.slots[i].map_or("air", |s| self.item_name(s.item)), i));
        }
        let names: Vec<&str> = options.iter().map(|o| o.0).collect();
        let Some(best) = best_tool(&names, block) else { return Ok(held) };
        let (name, slot) = options[best];
        if name == "air" {
            // a bare hand: any slot that does not wear out will do
            let free = (0..9).find(|i| {
                self.inv.player.slots[HOTBAR_START + i].is_none_or(|s| tables::max_damage(self.item_name(s.item)).is_none())
            });
            if let (Some(free), true) = (free, tables::max_damage(held).is_some()) {
                self.select(free)?;
            }
            return Ok(self.inv.held().map_or("air", |s| self.item_name(s.item)));
        }
        if slot != HOTBAR_START + self.inv.selected {
            self.hold_slot(slot)?;
        }
        Ok(name)
    }
}
