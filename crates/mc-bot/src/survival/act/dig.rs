//! Breaking blocks the survival way: start, keep swinging for the block's break time, stop,
//! then wait for the server's block update.

use super::dig_time::{harvests, ticks_to_break, Stance};
use super::error::{fail, Result};
use super::ids;
use super::session::Hands;
use super::safety::dig_hazard;
use super::walk::{eye_of, SURVIVAL_REACH};
use crate::world::{look_at, BlockPos, Face, Vec3, CLICK_REACH};
use mc_proto::buf::PacketBuf;
use std::time::Duration;

const START: i32 = 0;
const ABORT: i32 = 1;
const STOP: i32 = 2;
/// Extra ticks waited before "stop", against a server tick starting late.
const SPARE_TICKS: u32 = 1;
/// Pause between two blocks, like the vanilla client's.
const BETWEEN: Duration = Duration::from_millis(250);
pub use super::safety::SAFE_FALL;
/// Longest single block the bot will dig (obsidian by a diamond pickaxe is 9.4 s).
const MAX_TICKS: u32 = 400;

/// player_action: status, position, face, block action sequence.
pub fn dig_packet(status: i32, pos: BlockPos, face: Face, sequence: i32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(status);
    b.write_position(pos.x, pos.y, pos.z);
    b.write_u8(face as u8);
    b.write_varint(sequence);
    b
}

/// Whether a block that is no longer what it was has been broken (now open space or fluid).
/// Typical cause: the bot is in creative mode (a server keeper set it), where the server breaks
/// the block at once on the first action; survival digging never ends this way.
pub fn broken_early(now: Option<&str>) -> bool {
    now.is_some_and(|n| matches!(n, "air" | "cave_air" | "void_air" | "water" | "lava"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dug {
    pub block: &'static str,
    pub tool: &'static str,
    /// Whether the tool used lets the block drop its item.
    pub harvested: bool,
}

impl Hands {
    /// Turn to look at `point` (sent with the next position packet right away).
    pub fn look(&mut self, point: Vec3) -> Result<()> {
        let (yaw, pitch) = look_at(eye_of(self.client.feet), point);
        self.client.yaw = yaw;
        self.client.pitch = pitch;
        self.client.send_pos_look(true)?;
        self.tick()
    }

    fn send_dig(&mut self, status: i32, pos: BlockPos, face: Face) -> Result<()> {
        self.client.seq += 1;
        let b = dig_packet(status, pos, face, self.client.seq);
        self.client.conn.send(ids::SB_PLAYER_ACTION, b.as_slice())
    }

    /// Break the block at `pos`, which must be in reach and in sight, with the best tool held.
    /// Refuses a block the bot stands on; see [`Hands::dig_support`] for that.
    pub fn dig_block(&mut self, pos: BlockPos) -> Result<Dug> {
        self.dig(pos, false)
    }

    /// For a slice plan's `BREAK`: also a block under the bot's own feet (taking a pillar down),
    /// at the plan's reach ([`CLICK_REACH`]). A face must be in sight all the same.
    pub fn dig_support(&mut self, pos: BlockPos) -> Result<Dug> {
        self.dig(pos, true)
    }

    /// Why breaking `pos` now would endanger the bot (fall, liquid, falling block).
    pub fn hazard_of_digging(&self, pos: BlockPos) -> Option<String> {
        dig_hazard(&|p| self.block_name(p), &|p| self.is_solid(p), pos, self.client.feet)
    }

    fn dig(&mut self, pos: BlockPos, under_feet: bool) -> Result<Dug> {
        self.idle(Duration::from_millis(50))?;
        let Some(block) = self.block_name(pos) else { return fail("the block's chunk is not loaded") };
        if matches!(block, "air" | "cave_air" | "water" | "lava") {
            return fail(format!("nothing to dig at {pos:?} ({block})"));
        }
        let feet = self.client.feet;
        if !under_feet && pos.y < feet.y.floor() as i32 && pos.x == feet.x.floor() as i32 && pos.z == feet.z.floor() as i32 {
            return fail("refusing to dig the block the bot stands on");
        }
        if let Some(why) = self.hazard_of_digging(pos) {
            return fail(format!("not breaking {block} at {pos:?}: {why}"));
        }
        let reach = if under_feet { CLICK_REACH } else { SURVIVAL_REACH };
        let Some((face, point)) = self.sight_within(feet, pos, reach) else {
            return fail(format!("{block} at {pos:?} is out of reach or hidden"));
        };
        let tool = self.equip_for(block)?;
        let stance = Stance { on_ground: true, eyes_in_water: false };
        let Some(ticks) = ticks_to_break(tool, block, stance).filter(|t| *t <= MAX_TICKS) else {
            return fail(format!("{block} cannot be broken in reasonable time with {tool}"));
        };
        self.look(point)?;
        self.send_dig(START, pos, face)?;
        self.client.swing()?;
        if ticks > 0 {
            for t in 0..ticks + SPARE_TICKS {
                self.tick()?;
                if t % 5 == 4 {
                    self.client.swing()?;
                }
                // gone already: a server that breaks it early (fast tools, rules) did the job
                let now = self.block_name(pos);
                if now != Some(block) {
                    if broken_early(now) {
                        self.placed.remove(&pos);
                        self.idle(BETWEEN)?;
                        self.settle()?;
                        return Ok(Dug { block, tool, harvested: harvests(tool, block) });
                    }
                    self.send_dig(ABORT, pos, face)?;
                    self.settle()?;
                    return fail(format!("{block} at {pos:?} changed to {now:?} while digging"));
                }
                // the surroundings may change too: water or lava arriving, the floor going
                if let Some(why) = self.hazard_of_digging(pos) {
                    self.send_dig(ABORT, pos, face)?;
                    return fail(format!("stopped breaking {block} at {pos:?}: {why}"));
                }
            }
            self.send_dig(STOP, pos, face)?;
        }
        let gone = self.wait(Duration::from_secs(4), |h| h.block_name(pos) != Some(block))?;
        if !gone {
            self.send_dig(ABORT, pos, face)?;
            return fail(format!("the server did not break {block} at {pos:?}"));
        }
        self.placed.remove(&pos);
        self.idle(BETWEEN)?;
        // the footprint may have rested on the broken block
        self.settle()?;
        Ok(Dug { block, tool, harvested: harvests(tool, block) })
    }

    /// Walk into reach of `pos` and break it.
    pub fn mine(&mut self, pos: BlockPos) -> Result<Dug> {
        if self.sight_from(self.client.feet, pos).is_none() && !self.approach(pos)? {
            return fail(format!("no standing place from which {pos:?} is reachable and visible"));
        }
        self.dig_block(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_early_break_is_a_success_but_a_swap_or_unknown_is_not() {
        assert!(broken_early(Some("air")) && broken_early(Some("cave_air")));
        assert!(!broken_early(Some("dirt")) && !broken_early(None));
    }

    #[test]
    fn dig_packet_layout() {
        let b = dig_packet(STOP, BlockPos::new(1, 2, 3), Face::Up, 5);
        let mut r = PacketBuf::from_vec(b.into_vec());
        assert_eq!(r.read_varint().unwrap(), STOP);
        assert_eq!(r.read_position().unwrap(), (1, 2, 3));
        assert_eq!((r.read_u8().unwrap(), r.read_varint().unwrap(), r.remaining()), (1, 5, 0));
    }
}
