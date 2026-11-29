//! A straight, level bridge with side protection: per block forward a deck block, a curb on
//! each side of it and a rail on each curb. All five are in place before the bot steps on.

use super::hazard::{at, check_stand, good_floor, pos, Unsafe};
use super::world::{open, solid, View};
use crate::nav::Cell;
use crate::world::{BlockPos, Face};

pub const MAX_LENGTH: i32 = 32;
pub const BLOCKS_PER_STEP: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeStep {
    /// Sneak to the front edge of the current deck block (the next faces are only visible
    /// from there).
    Edge { cell: Cell, toward: Face },
    /// Place a block by clicking `face` of `support`.
    Place { at: BlockPos, support: BlockPos, face: Face },
    /// Step forward onto the finished segment.
    Advance(Cell),
}

pub fn sides(forward: Face) -> [Face; 2] {
    match forward {
        Face::North | Face::South => [Face::West, Face::East],
        _ => [Face::North, Face::South],
    }
}

/// The deck, both curbs and both rails around the feet cell `c` are solid.
pub fn protected(v: &dyn View, c: Cell, forward: Face) -> bool {
    let feet = pos(c);
    let deck = feet.below();
    good_floor(v, deck) && sides(forward).iter().all(|&s| solid(v, deck.offset(s)) && solid(v, feet.offset(s)))
}

/// Refuses lava level with the deck or higher near the corridor (it could flow onto it),
/// unknown blocks, and an obstructed walkway.
fn corridor_ok(v: &dyn View, feet: BlockPos, forward: Face) -> Result<(), &'static str> {
    for s in sides(forward) {
        for off in 0..=2 {
            let mut p = feet;
            for _ in 0..off {
                p = p.offset(s);
            }
            for dy in -1..=3 {
                match v.block(at(p, 0, dy, 0)) {
                    None => return Err("the bridge would leave the loaded area"),
                    Some("lava") => return Err("lava at deck level or above next to the bridge"),
                    Some(_) => {}
                }
            }
        }
    }
    if !open(v, feet) || !open(v, at(feet, 0, 1, 0)) || !open(v, at(feet, 0, 2, 0)) {
        return Err("the walkway is obstructed");
    }
    Ok(())
}

/// Bridge `length` blocks from `start` (a safe cell whose side ground is solid) toward
/// `forward`. The far end must be reached by the caller choosing the length.
pub fn plan_bridge(v: &dyn View, start: Cell, forward: Face, length: i32) -> Result<Vec<BridgeStep>, &'static str> {
    if matches!(forward, Face::Up | Face::Down) || !(1..=MAX_LENGTH).contains(&length) {
        return Err("a bridge is level and 1 to 32 blocks long");
    }
    // a bridge usually starts at an edge, so a ledge is fine here (the bot sneaks)
    if !matches!(check_stand(v, start), Ok(()) | Err(Unsafe::Ledge)) {
        return Err("the bridge must start on a safe cell");
    }
    let origin = pos(start);
    if !sides(forward).iter().all(|&s| solid(v, origin.below().offset(s))) {
        return Err("the start needs solid ground on both sides");
    }
    let mut out = Vec::new();
    // rails at the start anchor the first curbs
    for s in sides(forward) {
        let rail = origin.offset(s);
        if !solid(v, rail) {
            if !open(v, rail) {
                return Err("a rail position is occupied");
            }
            out.push(BridgeStep::Place { at: rail, support: rail.below(), face: Face::Up });
        }
    }
    let mut here = origin;
    for _ in 0..length {
        let next = here.offset(forward);
        corridor_ok(v, next, forward)?;
        out.push(BridgeStep::Edge { cell: (here.x, here.y, here.z), toward: forward });
        let deck = next.below();
        if !solid(v, deck) {
            out.push(BridgeStep::Place { at: deck, support: here.below(), face: forward });
        }
        for s in sides(forward) {
            let curb = deck.offset(s);
            if !solid(v, curb) {
                out.push(BridgeStep::Place { at: curb, support: here.below().offset(s), face: forward });
            }
        }
        for s in sides(forward) {
            let rail = next.offset(s);
            if !solid(v, rail) {
                out.push(BridgeStep::Place { at: rail, support: rail.below(), face: Face::Up });
            }
        }
        out.push(BridgeStep::Advance((next.x, next.y, next.z)));
        here = next;
    }
    Ok(out)
}

/// How many building blocks the plan uses.
pub fn blocks_needed(plan: &[BridgeStep]) -> i32 {
    plan.iter().filter(|s| matches!(s, BridgeStep::Place { .. })).count() as i32
}
