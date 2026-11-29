//! The bot's body with sneaking (the edge is never walked off) and the placement legality rules.

use crate::survival::combat::body::Body;
use crate::survival::combat::grid::Grid;
use crate::motion::{SPRINT_STEP, WALK_STEP};
use crate::world::{BlockPos, Face, Vec3};

/// Survival block reach used by the bot (the server allows a little more).
pub const REACH: f64 = 4.5;
pub const EYE: f64 = 1.62;
pub const EYE_SNEAK: f64 = 1.27;
/// Sneaking walks at 0.3 of the walking speed.
pub const SNEAK_STEP: f64 = WALK_STEP * 0.3;
pub const MAX_STEP: f64 = SPRINT_STEP;

#[derive(Debug, Clone, Copy)]
pub struct Rig {
    pub body: Body,
    pub sneak: bool,
}

/// Whether any solid block carries a body standing at (x, y) (0.6 wide footprint).
fn carried(grid: &dyn Grid, x: f64, y: f64, z: f64) -> bool {
    let cx = ((x - 0.3).floor() as i32)..=((x + 0.3 - 1e-7).floor() as i32);
    let cz = ((z - 0.3).floor() as i32)..=((z + 0.3 - 1e-7).floor() as i32);
    let by = (y - 1e-6).floor() as i32;
    cx.into_iter().any(|a| cz.clone().any(|c| grid.kind(BlockPos::new(a, by, c)).is_solid()))
}

impl Rig {
    pub fn at(feet: Vec3) -> Rig {
        Rig { body: Body::at(feet), sneak: false }
    }
    pub fn eye(&self) -> Vec3 {
        Vec3::new(self.body.feet.x, self.body.feet.y + if self.sneak { EYE_SNEAK } else { EYE }, self.body.feet.z)
    }
    /// One tick. A sneaking bot on the ground gets each axis of the move cut back until it
    /// would still stand on something (vanilla's edge safety).
    pub fn step(&mut self, grid: &dyn Grid, mut walk: (f64, f64), jump: bool) {
        let f = self.body.feet;
        if self.sneak && self.body.on_ground {
            // vanilla backs a sneaking player off the edge for the whole move, pushes included
            let v = self.body.vel;
            let (mut tx, mut tz) = (walk.0 + v.x, walk.1 + v.z);
            while tx != 0.0 && !carried(grid, f.x + tx, f.y, f.z) {
                tx = if tx.abs() < 0.05 { 0.0 } else { tx - 0.05 * tx.signum() };
            }
            while tz != 0.0 && !carried(grid, f.x + tx, f.y, f.z + tz) {
                tz = if tz.abs() < 0.05 { 0.0 } else { tz - 0.05 * tz.signum() };
            }
            if (tx, tz) != (walk.0 + v.x, walk.1 + v.z) {
                self.body.vel.x = 0.0;
                self.body.vel.z = 0.0;
                walk = (tx, tz);
            }
        }
        self.body.step(grid, walk, jump);
    }
}

/// The click point for placing at `target` against `support`'s `face` from `eye`, if it is legal:
/// in reach, the eye outside the face plane, the point in line of sight, and the bot's own body
/// (at `feet`) not in the target cell.
pub fn click_point(grid: &dyn Grid, eye: Vec3, feet: Vec3, support: BlockPos, face: Face) -> Option<Vec3> {
    let target = support.offset(face);
    let over = |v: f64, c: i32| v + 0.3 > f64::from(c) && v - 0.3 < f64::from(c) + 1.0;
    if over(feet.x, target.x) && over(feet.z, target.z) && feet.y + 1.8 > f64::from(target.y) && feet.y < f64::from(target.y) + 1.0 {
        return None;
    }
    let (dx, dy, dz) = face.offset();
    let c = support.center();
    let p = Vec3::new(c.x + f64::from(dx) * 0.5, c.y + f64::from(dy) * 0.5, c.z + f64::from(dz) * 0.5);
    let outside = (eye.x - p.x) * f64::from(dx) + (eye.y - p.y) * f64::from(dy) + (eye.z - p.z) * f64::from(dz);
    if outside <= 0.0 || eye.dist(p) > REACH {
        return None;
    }
    let n = (eye.dist(p) / 0.05).ceil() as i32;
    for i in 0..n {
        let t = f64::from(i) / f64::from(n);
        let q = Vec3::new(eye.x + (p.x - eye.x) * t, eye.y + (p.y - eye.y) * t, eye.z + (p.z - eye.z) * t);
        let cell = BlockPos::new(q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
        if grid.kind(cell).is_solid() {
            return None;
        }
    }
    Some(p)
}
