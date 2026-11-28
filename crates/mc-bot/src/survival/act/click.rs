//! Container clicks. The bot predicts nothing: it claims no slot changes and a cursor stack it
//! cannot have, so the server answers every click with the changed slots and the real cursor.

use super::error::{fail, Result};
use super::ids;
use super::session::Hands;
use super::slot::write_plain;
use mc_proto::buf::PacketBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// Pick up / put down the whole stack.
    Left,
    /// Put down one (or pick up half).
    Right,
    /// Shift-click: move to the other part of the window.
    Shift,
    /// Swap with hotbar slot 0..9.
    Swap(u8),
}

impl Click {
    /// (button, click type) on the wire.
    pub fn wire(self) -> (u8, i32) {
        match self {
            Click::Left => (0, 0),
            Click::Right => (1, 0),
            Click::Shift => (0, 1),
            Click::Swap(hotbar) => (hotbar, 2),
        }
    }
}

/// An item survival players cannot hold, used as the claimed cursor.
const NEVER_HELD: &str = "barrier";
const ACK: Duration = Duration::from_secs(5);

/// container_click: window, state id, slot, button, type, changed slots, cursor.
pub fn container_click(window: i32, state: i32, slot: i16, click: Click, claim: i32) -> PacketBuf {
    let (button, kind) = click.wire();
    let mut b = PacketBuf::new();
    b.write_u8(window as u8);
    b.write_varint(state);
    b.write_i16(slot);
    b.write_u8(button);
    b.write_varint(kind);
    b.write_varint(0);
    write_plain(&mut b, Some((claim, 1)));
    b
}

impl Hands {
    /// Click `slot` of the current window and wait until the server reported the outcome.
    pub fn click(&mut self, slot: usize, click: Click) -> Result<()> {
        self.apply();
        let claim = self.item_id(NEVER_HELD)?;
        let window = self.inv.window();
        if slot >= window.slots.len() {
            return fail(format!("slot {slot} is outside window {}", window.id));
        }
        let b = container_click(window.id, self.inv.state_id, slot as i16, click, claim);
        let seen = self.inv.cursor_reports;
        self.client.conn.send(ids::SB_CONTAINER_CLICK, b.as_slice())?;
        if !self.wait(ACK, |h| h.inv.cursor_reports > seen)? {
            return fail(format!("the server did not answer a click on slot {slot}"));
        }
        if self.inv.unreadable > 0 {
            return fail("an inventory packet had an item component the bot cannot decode");
        }
        Ok(())
    }

    /// Close the open container (or the player's 2x2 grid); the server returns loose items.
    pub fn close_container(&mut self) -> Result<()> {
        let id = self.inv.open.as_ref().map_or(0, |w| w.id);
        self.client.conn.send(ids::SB_CONTAINER_CLOSE, &[id as u8])?;
        self.inv.open = None;
        self.opened = None;
        self.inv.carried = None;
        self.idle(Duration::from_millis(250))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_packet_layout() {
        let b = container_click(2, 300, 37, Click::Swap(4), 9);
        // window, state VarInt, slot i16, button, type, no changed slots, claimed stack
        assert_eq!(b.as_slice(), [2, 0xac, 0x02, 0, 37, 4, 2, 0, 1, 9, 0, 0]);
    }
}
