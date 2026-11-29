//! Crafting with container clicks: the 2x2 grid of the inventory or a crafting table.

use super::click::Click;
use super::error::{fail, Result};
use super::ids::MENU_CRAFTING;
use super::inventory::Inventory;
use super::session::Hands;
use crate::world::BlockPos;
use std::time::Duration;

/// A shaped recipe as rows of item names, "" for a hole.
pub type Pattern<'a> = &'a [&'a [&'a str]];

/// Grid slot numbers (1-based, row-major) for each ingredient of `pattern` in a grid
/// `width` wide: (item name, slots). Errors if the pattern does not fit.
pub fn layout<'a>(pattern: Pattern<'a>, width: usize) -> Option<Vec<(&'a str, Vec<usize>)>> {
    if pattern.is_empty() || pattern.len() > width || pattern.iter().any(|r| r.len() > width) {
        return None;
    }
    let mut out: Vec<(&str, Vec<usize>)> = Vec::new();
    for (r, row) in pattern.iter().enumerate() {
        for (c, &item) in row.iter().enumerate().filter(|(_, i)| !i.is_empty()) {
            let slot = 1 + r * width + c;
            match out.iter_mut().find(|o| o.0 == item) {
                Some(o) => o.1.push(slot),
                None => out.push((item, vec![slot])),
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

impl Hands {
    /// Put `per_slot` of `item` into each of `slots` of the current window.
    pub(super) fn distribute(&mut self, item: i32, slots: &[usize], per_slot: i32) -> Result<()> {
        let mut source = None;
        for &slot in slots {
            for _ in 0..per_slot {
                if self.inv.carried.is_none() {
                    let Some(from) = Inventory::find_in(self.inv.window(), item) else {
                        return fail(format!("ran out of {}", self.item_name(item)));
                    };
                    self.click(from, Click::Left)?;
                    source = Some(from);
                }
                if self.inv.carried.is_none_or(|c| c.item != item) {
                    return fail("the cursor does not hold the expected item");
                }
                self.click(slot, Click::Right)?;
            }
        }
        if self.inv.carried.is_some() {
            let w = self.inv.window();
            let back = source.filter(|&s| w.slots[s].is_none()).or_else(|| w.storage().find(|&s| w.slots[s].is_none()));
            let Some(back) = back else { return fail("no free slot to put the rest down") };
            self.click(back, Click::Left)?;
        }
        Ok(())
    }

    /// Fill the grid of the current window and take `times` results. Returns the items gained.
    fn craft_here(&mut self, pattern: Pattern, width: usize, output: &str, times: i32) -> Result<i32> {
        let out_id = self.item_id(output)?;
        let Some(parts) = layout(pattern, width) else { return fail("the recipe does not fit this grid") };
        for (name, slots) in &parts {
            let need = slots.len() as i32 * times;
            if self.count_of(name) < need {
                return fail(format!("need {need} {name}, have {}", self.count_of(name)));
            }
        }
        if self.inv.free_storage_slots() == 0 {
            return fail("the inventory is full");
        }
        let before = self.inv.count(out_id);
        for (name, slots) in &parts {
            let id = self.item_id(name)?;
            self.distribute(id, slots, times)?;
        }
        // the result slot is filled by the server as the grid changes
        if !self.wait(Duration::from_secs(3), |h| h.inv.window().slots[0].is_some_and(|s| s.item == out_id))? {
            let got = self.inv.window().slots[0].map(|s| self.item_name(s.item));
            return fail(format!("the grid offers {got:?} instead of {output}"));
        }
        self.click(0, Click::Shift)?;
        // a grid that still holds ingredients means the results did not all fit
        if self.inv.window().slots[1..=width * width].iter().any(Option::is_some) {
            let made = self.inv.count(out_id) - before;
            return fail(format!("the inventory is full: only {made} {output} fitted"));
        }
        Ok(self.inv.count(out_id) - before)
    }

    /// Craft `times` times in the inventory's 2x2 grid.
    pub fn craft_inventory(&mut self, pattern: Pattern, output: &str, times: i32) -> Result<i32> {
        if self.inv.open.is_some() {
            self.close_container()?;
        }
        let result = self.retry_window(output, |h| h.craft_here(pattern, 2, output, times));
        // closing returns whatever is left on the grid or the cursor
        self.close_container()?;
        result.and_then(|n| if n > 0 { Ok(n) } else { fail(format!("crafted no {output}")) })
    }

    /// Craft `times` times at the crafting table standing at `table`.
    pub fn craft_table(&mut self, table: BlockPos, pattern: Pattern, output: &str, times: i32) -> Result<i32> {
        let result = self.retry_window(output, |h| {
            if h.inv.open.is_none() {
                h.open_container(table, MENU_CRAFTING)?;
            }
            h.craft_here(pattern, 3, output, times)
        });
        self.close_container()?;
        result.and_then(|n| if n > 0 { Ok(n) } else { fail(format!("crafted no {output}")) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_slots_are_row_major() {
        let pickaxe: Pattern = &[&["p", "p", "p"], &["", "s", ""], &["", "s", ""]];
        assert_eq!(layout(pickaxe, 3), Some(vec![("p", vec![1, 2, 3]), ("s", vec![5, 8])]));
        assert_eq!(layout(pickaxe, 2), None);
        assert_eq!(layout(&[&["p", "p"], &["p", "p"]], 2), Some(vec![("p", vec![1, 2, 3, 4])]));
        assert_eq!(layout(&[&["p"], &["p"]], 3), Some(vec![("p", vec![1, 4])]));
        assert_eq!(layout(&[&[""]], 3), None);
    }
}
