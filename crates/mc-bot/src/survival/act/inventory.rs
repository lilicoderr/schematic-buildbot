//! Server-authoritative inventory: the player window (id 0) and at most one open container.
//! The bot never predicts a click result; it applies what the server sends.

use super::slot::{read_stack, Stack};
use mc_proto::buf::PacketBuf;

/// Slots of the player window: 0 result, 1-4 craft grid, 5-8 armour, 9-35 main, 36-44 hotbar, 45 off hand.
pub const PLAYER_SLOTS: usize = 46;
pub const HOTBAR_START: usize = 36;
/// Main inventory plus hotbar, the 36 slots every container window ends with.
pub const STORAGE: usize = 36;

#[derive(Debug, Clone, Default)]
pub struct Window {
    pub id: i32,
    pub slots: Vec<Option<Stack>>,
    /// Container data values (furnace: burn left, burn total, cook progress, cook total).
    pub data: [i16; 4],
}

impl Window {
    /// First of the 36 storage slots (main inventory, then hotbar) in this window.
    pub fn storage_start(&self) -> usize {
        if self.id == 0 {
            9
        } else {
            self.slots.len().saturating_sub(STORAGE)
        }
    }

    pub fn storage(&self) -> std::ops::Range<usize> {
        let s = self.storage_start();
        s..(s + STORAGE).min(self.slots.len())
    }
}

#[derive(Debug)]
pub struct Inventory {
    pub player: Window,
    pub open: Option<Window>,
    /// The stack on the mouse cursor.
    pub carried: Option<Stack>,
    pub state_id: i32,
    /// Selected hotbar slot 0..9.
    pub selected: usize,
    /// Number of times the server reported the cursor: the click acknowledgement (see `click`).
    pub cursor_reports: u64,
    /// Packets with an item component the bot cannot decode.
    pub unreadable: u32,
}

impl Default for Inventory {
    fn default() -> Self {
        let player = Window { id: 0, slots: vec![None; PLAYER_SLOTS], data: [0; 4] };
        Inventory { player, open: None, carried: None, state_id: 0, selected: 0, cursor_reports: 0, unreadable: 0 }
    }
}

impl Inventory {
    pub fn window(&self) -> &Window {
        self.open.as_ref().unwrap_or(&self.player)
    }

    pub fn window_mut(&mut self, id: i32) -> Option<&mut Window> {
        if id == 0 {
            return Some(&mut self.player);
        }
        self.open.as_mut().filter(|w| w.id == id)
    }

    /// container_set_content: window u8, state id, stacks, carried stack.
    pub fn on_content(&mut self, b: &mut PacketBuf) -> Option<()> {
        let id = i32::from(b.read_u8().ok()?);
        let state = b.read_varint().ok()?;
        let n = usize::try_from(b.read_varint().ok()?).ok().filter(|n| *n <= 128)?;
        let mut slots = Vec::with_capacity(n);
        for _ in 0..n {
            slots.push(read_stack(b)?);
        }
        let carried = read_stack(b)?;
        // the player window has a fixed size that the rest of the bot indexes into
        if id == 0 && slots.len() != PLAYER_SLOTS {
            return None;
        }
        self.state_id = state;
        self.carried = carried;
        self.cursor_reports += 1;
        if let Some(w) = self.window_mut(id) {
            w.slots = slots;
        }
        self.mirror_storage(id);
        Some(())
    }

    /// container_set_slot: window i8 (-1 cursor, -2 player inventory index), state id, slot, stack.
    pub fn on_slot(&mut self, b: &mut PacketBuf) -> Option<()> {
        let id = i32::from(b.read_i8().ok()?);
        let state = b.read_varint().ok()?;
        let slot = i32::from(b.read_i16().ok()?);
        let stack = read_stack(b)?;
        if id == -2 {
            // inventory index: 0-8 hotbar, 9-35 main
            let i = usize::try_from(slot).ok()?;
            let at = if i < 9 { HOTBAR_START + i } else { i };
            if i < 36 {
                self.player.slots[at] = stack;
            }
            return Some(());
        }
        if id == -1 {
            if slot == -1 {
                self.carried = stack;
                self.cursor_reports += 1;
                self.state_id = state;
            }
            return Some(());
        }
        self.state_id = state;
        let w = self.window_mut(id)?;
        *w.slots.get_mut(usize::try_from(slot).ok()?)? = stack;
        self.mirror_storage(id);
        Some(())
    }

    /// The 36 storage slots of an open container are the player's own.
    fn mirror_storage(&mut self, id: i32) {
        let Some(w) = self.open.as_ref().filter(|w| w.id == id && id != 0) else { return };
        if w.slots.len() >= STORAGE {
            let part = w.slots[w.storage()].to_vec();
            self.player.slots[9..9 + STORAGE].clone_from_slice(&part);
        }
    }

    /// container_set_data: window u8, index i16, value i16.
    pub fn on_data(&mut self, b: &mut PacketBuf) -> Option<()> {
        let id = i32::from(b.read_u8().ok()?);
        let index = usize::try_from(b.read_i16().ok()?).ok()?;
        let value = b.read_i16().ok()?;
        *self.window_mut(id)?.data.get_mut(index)? = value;
        Some(())
    }

    /// Items of this id in main inventory plus hotbar.
    pub fn count(&self, item: i32) -> i32 {
        self.player.slots[9..45].iter().flatten().filter(|s| s.item == item).map(|s| s.count).sum()
    }

    /// First slot of `window` (storage part) holding `item`.
    pub fn find_in(window: &Window, item: i32) -> Option<usize> {
        window.storage().find(|&i| window.slots[i].is_some_and(|s| s.item == item))
    }

    /// The stack in the selected hotbar slot.
    pub fn held(&self) -> Option<Stack> {
        self.player.slots[HOTBAR_START + self.selected]
    }

    pub fn free_storage_slots(&self) -> usize {
        self.player.slots[9..45].iter().filter(|s| s.is_none()).count()
    }
}

#[cfg(test)]
#[path = "inventory_tests.rs"]
mod tests;
