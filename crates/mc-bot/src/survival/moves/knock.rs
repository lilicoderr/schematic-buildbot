//! Knockback during a bridge (arrow, zombie): predict the trajectory with the body physics from
//! the tick the velocity packet arrives, then either hold on (counter input plus sneaking: vanilla
//! backs a sneaking player off the edge), or, if the push carries the bot off, clutch in the air.
use super::bridge::{stand_cell, Act};
use super::clutch::{decide, Clutch, Dim, Kit};
use super::phys::{Rig, SNEAK_STEP};
use crate::motion::WALK_STEP;
use crate::survival::combat::grid::Grid;
use crate::world::Vec3;

const LOOKAHEAD: usize = 18;

/// Whether `rig`, doing `walk` each tick (sneaking or not), is still on its height afterwards.
pub fn survives(grid: &dyn Grid, rig: &Rig, walk: (f64, f64), sneak: bool) -> bool {
    let mut r = *rig;
    r.sneak = sneak;
    let y0 = r.body.feet.y;
    for _ in 0..LOOKAHEAD {
        r.step(grid, walk, false);
        if r.body.feet.y < y0 - 0.5 {
            return false;
        }
    }
    r.body.on_ground
}

/// The wish that pushes against the bot's own horizontal speed, `stride` long.
fn against(v: Vec3, stride: f64) -> (f64, f64) {
    let d = v.x.hypot(v.z);
    if d < 1e-9 { (0.0, 0.0) } else { (-v.x / d * stride, -v.z / d * stride) }
}

#[derive(Debug, Default, Clone)]
pub struct Recovery {
    pub fell_from: f64,
    /// The block level of the surface the bot last stood on.
    pub level: i32,
    pub clutches: u32,
    pub saves: u32,
}

impl Recovery {
    /// `Some(act)` when the bot is being pushed (or falling) and this takes over from the bridge.
    /// A place in the act is a clutch block; `water` is set when the bucket should be used.
    pub fn step(&mut self, grid: &dyn Grid, rig: &Rig, dim: Dim, kit: Kit) -> Option<(Act, Clutch)> {
        let b = &rig.body;
        let pushed = b.vel.x.abs() > 0.02 || b.vel.z.abs() > 0.02;
        if b.on_ground && !pushed {
            self.fell_from = b.feet.y;
            self.level = b.feet.y.round() as i32 - 1;
            let at = crate::world::BlockPos::new(b.feet.x.floor() as i32, b.feet.y.floor() as i32, b.feet.z.floor() as i32);
            return match decide(grid, rig, dim, kit, b.feet.y) {
                Clutch::PickUp { .. } => Some((Act::default(), Clutch::PickUp { at })),
                _ => None,
            };
        }
        if !b.on_ground {
            if let Some((support, face)) = super::clutch::catch(grid, rig, kit.blocks, self.level) {
                self.clutches += 1;
                return Some((Act { place: Some((support, face)), first: true, ..Act::default() }, Clutch::Block { support, face }));
            }
            let c = decide(grid, rig, dim, kit, self.fell_from.max(b.feet.y));
            if c != Clutch::None {
                self.clutches += 1;
                let mut act = Act { sneak: false, ..Act::default() };
                if let Clutch::Block { support, face } = c {
                    act.place = Some((support, face));
                    act.first = true;
                }
                return Some((act, c));
            }
            return Some((Act::default(), Clutch::None));
        }
        // still on the bridge, but sliding: hold on, or run back onto it if holding is not enough
        for (stride, sneak) in [(SNEAK_STEP, true), (WALK_STEP, true), (WALK_STEP, false)] {
            let w = against(b.vel, stride);
            if survives(grid, rig, w, sneak) {
                self.saves += 1;
                return Some((Act { walk: w, sneak, ..Act::default() }, Clutch::None));
            }
        }
        let _ = stand_cell;
        Some((Act { sneak: true, ..Act::default() }, Clutch::None))
    }
}
