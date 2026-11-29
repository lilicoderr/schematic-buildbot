//! The step list that builds and lights a portal from obsidian carried in the inventory, using
//! a temporary three-step staircase for the upper rows and two temporary top corners.

use super::frame::{inspect, site_is_clear, Frame};
use super::world::View;
use super::frame::Axis;
use crate::nav::Cell;
use crate::world::{BlockPos, Face};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildStep {
    /// Walk (ground-legal route) until the feet are in this cell.
    Stand(Cell),
    /// Place the portal block.
    Obsidian(BlockPos),
    /// Place a temporary filler block (cobblestone or netherrack).
    Temp(BlockPos),
    /// Place a portal block sideways, against `face` of `support`.
    Hang { support: BlockPos, face: Face },
    /// Take a temporary block away again.
    Remove(BlockPos),
    /// Use flint and steel on the top face of this frame block.
    Light(BlockPos),
}

/// Temporary blocks needed in the inventory (all but two come back when dug).
pub const TEMP_BLOCKS: i32 = 10;
pub const OBSIDIAN_BLOCKS: i32 = 10;

fn cell(p: BlockPos) -> Cell {
    (p.x, p.y, p.z)
}

pub fn script(f: &Frame) -> Vec<BuildStep> {
    use BuildStep::{Hang, Light, Obsidian, Remove, Stand, Temp};
    // the direction of growing u: the top row hangs off the left corner
    let along = if f.axis == Axis::X { Face::East } else { Face::South };
    let h = |u| Hang { support: f.at(u, 4, 0), face: along };
    let o = |u, v| Obsidian(f.at(u, v, 0));
    let t = |u, v, w| Temp(f.at(u, v, w));
    let s = |u, v, w| Stand(cell(f.at(u, v, w)));
    // bottom row (with its corners) and the first side row, from the ground
    let mut out = vec![s(1, 0, 3), o(1, 0), o(2, 0), t(0, 0, 0), t(3, 0, 0), o(0, 1), o(3, 1)];
    // staircase in front: columns 1, 2 and (later) 3 high
    out.extend([s(1, 0, 4), t(0, 0, 2), t(1, 0, 2), t(2, 0, 2), t(1, 1, 2), t(2, 1, 2)]);
    // second row from the first step, third row from the second
    out.extend([s(0, 1, 2), o(0, 2), o(3, 2)]);
    out.extend([s(1, 2, 2), o(0, 3), o(3, 3), t(2, 2, 2)]);
    // top corners, then the top row hung against the left corner
    out.extend([s(2, 3, 2), t(0, 4, 0), t(3, 4, 0), h(0), h(1)]);
    // clean up: stairs from the top down, then the top corners
    out.push(s(1, 0, 4));
    for (u, v) in [(2, 2), (2, 1), (2, 0), (1, 1), (1, 0), (0, 0)] {
        out.push(Remove(f.at(u, v, 2)));
    }
    out.extend([s(1, 0, 2), Remove(f.at(0, 4, 0)), Remove(f.at(3, 4, 0)), Light(f.at(1, 0, 0))]);
    out
}

/// What the build needs, checked before the first block is placed.
#[derive(Debug, Clone, Copy)]
pub struct Supplies {
    pub obsidian: i32,
    pub temp: i32,
    pub flint_and_steel: i32,
}

pub fn preflight(v: &dyn View, f: &Frame, have: Supplies) -> Result<(), String> {
    if have.obsidian < OBSIDIAN_BLOCKS {
        return Err(format!("need {OBSIDIAN_BLOCKS} obsidian, have {}", have.obsidian));
    }
    if have.temp < TEMP_BLOCKS {
        return Err(format!("need {TEMP_BLOCKS} temporary blocks, have {}", have.temp));
    }
    if have.flint_and_steel < 1 {
        return Err("need flint_and_steel".into());
    }
    if inspect(v, f).missing.len() != 10 || !site_is_clear(v, f) {
        return Err("the site is not flat, empty and dry".into());
    }
    Ok(())
}

/// A clear site near `around`, searched in growing squares (bounded by `radius`).
pub fn find_site(v: &dyn View, around: Cell, radius: i32) -> Option<Frame> {
    for r in 0..=radius.min(24) {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs().max(dz.abs()) != r {
                    continue;
                }
                let origin = BlockPos::new(around.0 + dx, around.1, around.2 + dz);
                for axis in [Axis::X, Axis::Z] {
                    for front in [1, -1] {
                        let f = Frame { origin, axis, front };
                        if site_is_clear(v, &f) {
                            return Some(f);
                        }
                    }
                }
            }
        }
    }
    None
}
