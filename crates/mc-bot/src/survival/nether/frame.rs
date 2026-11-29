//! The 4x5 nether portal frame (2x3 inside): layout, state in the world, and finding frames,
//! including broken ones such as ruined portals.

use super::hazard::good_floor;
use super::world::{is, open, View};
use crate::world::BlockPos;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Z,
}

/// `origin` is the bottom corner (u = 0, v = 0). `u` runs along the axis, `v` up, `w` out of the
/// front side (`front` is +1 or -1 on the other horizontal axis). The ground is at `v = -1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub origin: BlockPos,
    pub axis: Axis,
    pub front: i32,
}

impl Frame {
    pub fn at(&self, u: i32, v: i32, w: i32) -> BlockPos {
        let (o, w) = (self.origin, w * self.front);
        match self.axis {
            Axis::X => BlockPos::new(o.x + u, o.y + v, o.z + w),
            Axis::Z => BlockPos::new(o.x + w, o.y + v, o.z + u),
        }
    }

    /// The ten blocks that must be obsidian, bottom up.
    pub fn obsidian(&self) -> Vec<BlockPos> {
        let uv = [(1, 0), (2, 0), (0, 1), (3, 1), (0, 2), (3, 2), (0, 3), (3, 3), (1, 4), (2, 4)];
        uv.iter().map(|&(u, v)| self.at(u, v, 0)).collect()
    }

    /// The corners: any block or none.
    pub fn corners(&self) -> [BlockPos; 4] {
        [self.at(0, 0, 0), self.at(3, 0, 0), self.at(0, 4, 0), self.at(3, 4, 0)]
    }

    /// The six cells that become portal blocks.
    pub fn interior(&self) -> Vec<BlockPos> {
        (1..=3).flat_map(|v| [self.at(1, v, 0), self.at(2, v, 0)]).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameState {
    /// Frame positions that are not obsidian yet.
    pub missing: Vec<BlockPos>,
    /// Interior cells the server would not accept (only air, fire and portal count as empty).
    pub blocked: Vec<BlockPos>,
    pub lit: bool,
}

impl FrameState {
    pub fn ready_to_light(&self) -> bool {
        self.missing.is_empty() && self.blocked.is_empty() && !self.lit
    }
}

fn counts_empty(name: &str) -> bool {
    matches!(name, "air" | "cave_air" | "fire" | "soul_fire" | "nether_portal")
}

pub fn inspect(v: &dyn View, f: &Frame) -> FrameState {
    let missing = f.obsidian().into_iter().filter(|&p| !is(v, p, "obsidian")).collect();
    let interior = f.interior();
    let blocked = interior.iter().copied().filter(|&p| !v.block(p).is_some_and(counts_empty)).collect();
    let lit = interior.iter().all(|&p| is(v, p, "nether_portal"));
    FrameState { missing, blocked, lit }
}

/// The best frame through any of the `seeds` (obsidian or portal positions): the one with the
/// fewest missing blocks, needing at least `min_present` obsidian.
pub fn best_frame(v: &dyn View, seeds: &[BlockPos], min_present: usize) -> Option<(Frame, FrameState)> {
    let mut best: Option<(Frame, FrameState)> = None;
    for &s in seeds.iter().take(256) {
        for axis in [Axis::X, Axis::Z] {
            for du in 0..4 {
                for dv in 0..5 {
                    let origin = match axis {
                        Axis::X => BlockPos::new(s.x - du, s.y - dv, s.z),
                        Axis::Z => BlockPos::new(s.x, s.y - dv, s.z - du),
                    };
                    let f = Frame { origin, axis, front: 1 };
                    if !f.obsidian().contains(&s) && !f.interior().contains(&s) {
                        continue;
                    }
                    let state = inspect(v, &f);
                    let better = best.as_ref().is_none_or(|b| state.missing.len() < b.1.missing.len());
                    if 10 - state.missing.len() >= min_present && better {
                        best = Some((f, state));
                    }
                }
            }
        }
    }
    best
}

/// A place to build: flat solid ground under the frame and the working area, free air above it,
/// and no fluid anywhere near.
pub fn site_is_clear(v: &dyn View, f: &Frame) -> bool {
    let ground = (-2..=5).all(|u| (-1..=5).all(|w| good_floor(v, f.at(u, -1, w))));
    let air = (-2..=5).all(|u| (-1..=5).all(|w| (0..=5).all(|y| open(v, f.at(u, y, w)))));
    let dry = (-4..=7).all(|u| {
        (-3..=7).all(|w| (-2..=7).all(|y| v.block(f.at(u, y, w)).is_some_and(|n| !super::world::is_fluid(n))))
    });
    ground && air && dry
}
