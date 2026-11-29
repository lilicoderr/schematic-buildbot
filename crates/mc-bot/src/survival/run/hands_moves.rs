//! Moves the action layer does not have: one planned step, bridging, pillaring, respawning.

use crate::motion::JUMP_ARC;
use crate::nav::{cell_feet, Cell};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::Hands;
use crate::world::{BlockPos, Face};
use mc_proto::buf::PacketBuf;
use std::time::Duration;

/// Serverbound client_command in 1.21.1; value 0 asks to respawn.
const SB_CLIENT_COMMAND: i32 = 0x09;
/// How far past the middle of its block the bot leans out to see the side it builds against
/// (the 0.6 wide body still rests on the block up to 0.8).
const LEAN: f64 = 0.74;

impl Hands {
    pub(super) fn step_to(&mut self, to: Cell) -> Result<()> {
        let from = self.cell();
        let centre = cell_feet(from);
        self.client.walk_to(centre.x, centre.z)?;
        self.client.walk_cells(&[from, to])?;
        self.apply();
        self.alive()?;
        // in water the bot floats where it is: settling would sink it
        if !self.in_water(from) && !self.in_water(to) {
            self.settle()?;
        }
        self.idle(Duration::from_millis(30))?;
        if self.cell() != to {
            return fail(format!("the step to {to:?} ended at {:?}", self.cell()));
        }
        Ok(())
    }

    fn in_water(&self, c: Cell) -> bool {
        self.block_name(BlockPos::new(c.0, c.1, c.2)) == Some("water")
    }

    /// Rise one block in small steps, like holding jump in water.
    pub(super) fn swim_step(&mut self) -> Result<()> {
        let start = self.cell();
        if !self.in_water(start) {
            return fail("not in water");
        }
        let centre = cell_feet(start);
        self.client.walk_to(centre.x, centre.z)?;
        let target = f64::from(start.1 + 1);
        for _ in 0..20 {
            if self.client.feet.y >= target - 1e-9 {
                break;
            }
            self.client.feet.y = (self.client.feet.y + 0.12).min(target);
            self.client.send_pos_look(false)?;
            self.tick()?;
        }
        self.alive()
    }

    pub(super) fn bridge_with(&mut self, item: &str, floor: BlockPos) -> Result<()> {
        let from = self.cell();
        let centre = cell_feet(from);
        let (dx, dz) = (f64::from(floor.x - from.0), f64::from(floor.z - from.2));
        if floor.y != from.1 - 1 || dx.abs() + dz.abs() != 1.0 {
            return fail("a bridge block must go beside the block stood on");
        }
        self.equip(item)?;
        self.client.walk_to(centre.x, centre.z)?;
        self.client.set_sneak(true)?;
        let placed = self
            .client
            .walk_to(centre.x + LEAN * dx, centre.z + LEAN * dz)
            .and_then(|()| self.place_block(item, floor));
        // step back before standing up
        let back = self.client.walk_to(centre.x, centre.z);
        self.client.set_sneak(false)?;
        back?;
        placed
    }

    pub(super) fn pillar_with(&mut self, item: &str) -> Result<()> {
        let (x, y, z) = self.cell();
        let centre = cell_feet((x, y, z));
        self.equip(item)?;
        self.client.walk_to(centre.x, centre.z)?;
        let cell = BlockPos::new(x, y, z);
        let before = self.count_of(item);
        for rise in JUMP_ARC {
            self.client.feet.y = f64::from(y) + rise;
            self.client.send_pos_look(false)?;
            self.tick()?;
        }
        self.client.pitch = 90.0;
        self.client.send_pos_look(false)?;
        self.client.use_item_on(cell.below(), Face::Up, (0.5, 1.0, 0.5))?;
        let done = self.wait(Duration::from_secs(2), |h| h.block_name(cell) == Some(item) && h.count_of(item) < before)?;
        // land on the new block, or back where the jump began
        self.client.feet.y = f64::from(y + i32::from(done));
        self.client.send_pos_look(true)?;
        self.tick()?;
        if !done {
            return fail(format!("the server did not accept the pillar block at {cell:?}"));
        }
        Ok(())
    }

    pub(super) fn come_back(&mut self) -> Result<()> {
        // death shows as a kick reason in the connection layer
        self.client.kicked = None;
        self.idle(Duration::from_millis(1500))?;
        self.client.kicked = None;
        self.client.chunks.clear();
        self.drops.items.clear();
        self.inv.open = None;
        self.inv.carried = None;
        self.vitals.health = 20.0;
        self.vitals.food = 20;
        let teleports = self.client.teleports;
        let mut request = PacketBuf::new();
        request.write_varint(0);
        self.client.conn.send(SB_CLIENT_COMMAND, request.as_slice())?;
        if !self.wait(Duration::from_secs(15), |h| h.client.teleports > teleports)? {
            return fail("the server sent no position after the respawn request");
        }
        self.idle(Duration::from_secs(4))?;
        self.client.land()?;
        self.apply();
        self.alive()
    }
}
