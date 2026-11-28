//! One plan step carried out in survival: items leave the inventory, breaking takes real time,
//! and every placement waits for the server to show the block.

use crate::exec::to_placement;
use crate::exec_repair::Offset;
use crate::motion::JUMP_ARC;
use crate::nav::Cell;
use crate::plan::ClickStep;
use crate::schematic::split_state;
use crate::survival::act::error::{fail, Result};
use crate::survival::act::walk::eye_of;
use crate::survival::act::Hands;
use crate::world::{look_at, BlockPos, Face};
use std::time::Duration;

const CONFIRM: Duration = Duration::from_secs(4);

/// The server's state of `at` compared with `state`; `None` when they agree.
pub fn wrong_state(h: &Hands, at: BlockPos, state: &str) -> Option<String> {
    crate::verify::difference(state, h.client.chunks.state(at).map(|s| s as i32))
}

/// Place `item` so that `state` appears at `at` (plan coordinates in `clicks`, moved by `off`).
pub fn place(h: &mut Hands, item: &str, at: BlockPos, state: &str, clicks: &[ClickStep], yaw: Option<f32>, off: Offset) -> Result<()> {
    let name = split_state(state).0;
    let plan = to_placement(state, clicks, yaw, off);
    // scaffold may have turned from dirt into grass block; any other block there is a surprise
    if h.is_solid(at) {
        return match wrong_state(h, at, state) {
            None => Ok(()), // already there (a resumed step)
            Some(why) => fail(format!("{at:?} is occupied: wanted {state}, {why}")),
        };
    }
    h.equip(item)?;
    let (look_yaw, pitch) = look_at(eye_of(h.client.feet), at.center());
    h.client.yaw = plan.yaw.unwrap_or(look_yaw);
    h.client.pitch = plan.pitch.unwrap_or(pitch);
    h.client.send_pos_look(true)?;
    h.tick()?;
    if plan.sneak {
        h.client.set_sneak(true)?;
    }
    for click in &plan.clicks {
        h.client.use_item_on(click.support, click.face, click.cursor)?;
        h.wait(CONFIRM, |h| h.client.acked >= h.client.seq)?;
        h.tick()?;
    }
    if plan.sneak {
        h.client.set_sneak(false)?;
    }
    if !h.wait(CONFIRM, |h| h.block_name(at) == Some(name.as_str()))? {
        return fail(format!("the server did not place {state} at {at:?} (now {:?})", h.block_name(at)));
    }
    Ok(())
}

/// Jump and put the scaffold block into the cell the bot stood in, then land on it.
pub fn pillar(h: &mut Hands, base: Cell, item: &str) -> Result<()> {
    let (x, y, z) = base;
    let (cell, floor) = (BlockPos::new(x, y, z), BlockPos::new(x, y - 1, z));
    if h.cell() != base || !h.is_solid(floor) || h.is_solid(BlockPos::new(x, y + 2, z)) {
        return fail(format!("cannot pillar at {base:?} from {:?}", h.cell()));
    }
    h.equip(item)?;
    h.client.pitch = 90.0;
    for rise in JUMP_ARC {
        h.client.feet.y = f64::from(y) + rise;
        h.client.send_pos(false)?;
        h.tick()?;
    }
    h.client.send_pos_look(false)?;
    h.client.use_item_on(floor, Face::Up, (0.5, 1.0, 0.5))?;
    if !h.wait(Duration::from_secs(2), |h| h.block_name(cell) == Some(item))? {
        h.client.fall_to(f64::from(y))?;
        h.apply();
        return fail(format!("the pillar block at {cell:?} was refused"));
    }
    h.client.feet.y = f64::from(y + 1);
    h.client.send_pos_look(true)?;
    h.tick()
}

/// Break a scaffold block of the plan. Returns false if it was gone already.
pub fn remove(h: &mut Hands, at: BlockPos) -> Result<bool> {
    h.idle(Duration::from_millis(50))?;
    if !h.is_solid(at) {
        return Ok(false);
    }
    let dug = h.dig_support(at)?;
    if !dug.harvested {
        return fail(format!("{} at {at:?} gave no drop with {}", dug.block, dug.tool));
    }
    Ok(true)
}
