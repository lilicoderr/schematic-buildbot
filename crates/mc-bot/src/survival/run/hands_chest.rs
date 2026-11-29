//! Moving whole stacks between the inventory and a chest.

use crate::survival::act::click::Click;
use crate::survival::act::error::Result;
use crate::survival::act::Hands;
use crate::world::BlockPos;

/// Menu type of a single chest (generic_9x3) in 1.21.1.
const MENU_CHEST: i32 = 2;

impl Hands {
    /// The carried items by name, for the closing report.
    pub fn inv_summary(&self) -> std::collections::BTreeMap<String, u32> {
        use super::body::Body;
        let inv = self.carried();
        let mut out = inv.items;
        for t in inv.tools {
            *out.entry(t.0).or_default() += 1;
        }
        out
    }

    pub(super) fn chest_put(&mut self, chest: BlockPos, items: &[(String, u32)]) -> Result<Vec<(String, u32)>> {
        self.open_container(chest, MENU_CHEST)?;
        let moved = self.put_all(items);
        self.close_container()?;
        moved
    }

    fn put_all(&mut self, items: &[(String, u32)]) -> Result<Vec<(String, u32)>> {
        let mut out = Vec::new();
        for (name, count) in items {
            let id = self.item_id(name)?;
            let mut moved = 0;
            let slots: Vec<usize> = self.inv.window().storage().collect();
            for slot in slots {
                let Some(stack) = self.inv.window().slots[slot].filter(|s| s.item == id) else { continue };
                let n = stack.count.max(0) as u32;
                if moved + n > *count {
                    continue;
                }
                self.click(slot, Click::Shift)?;
                let left = self.inv.window().slots[slot].map_or(0, |s| s.count.max(0) as u32);
                moved += n.saturating_sub(left);
            }
            if moved > 0 {
                out.push((name.clone(), moved));
            }
        }
        Ok(out)
    }

    pub(super) fn chest_take(&mut self, chest: BlockPos, item: &str, count: u32) -> Result<u32> {
        let id = self.item_id(item)?;
        self.open_container(chest, MENU_CHEST)?;
        let taken = self.take_stacks(id, count);
        self.close_container()?;
        taken
    }

    fn take_stacks(&mut self, id: i32, count: u32) -> Result<u32> {
        let mut got = 0;
        for slot in 0..self.inv.window().storage_start() {
            if got >= count {
                break;
            }
            let Some(stack) = self.inv.window().slots[slot].filter(|s| s.item == id) else { continue };
            self.click(slot, Click::Shift)?;
            let left = self.inv.window().slots[slot].map_or(0, |s| s.count);
            got += (stack.count - left).max(0) as u32;
        }
        Ok(got)
    }
}
