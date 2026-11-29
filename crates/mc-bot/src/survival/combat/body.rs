//! The bot's own movement, one client tick at a time: walking within vanilla speeds, jumping,
//! gravity and the server's knockback, against full blocks. It never hovers.

use super::grid::Grid;
use crate::motion::{SPRINT_STEP, WALK_STEP};
use crate::nav::{cell_feet, feet_cell, Cell};
use crate::world::{BlockPos, Vec3};

const HALF: f64 = 0.3;
const HEIGHT: f64 = 1.8;
const GRAVITY: f64 = 0.08;
const AIR_DRAG: f64 = 0.98;
const GROUND_FRICTION: f64 = 0.546;
const AIR_FRICTION: f64 = 0.91;
const JUMP: f64 = 0.42;
/// Using an item slows a vanilla player to a fifth.
pub const BLOCKING_STEP: f64 = WALK_STEP * 0.2;

#[derive(Debug, Clone, Copy)]
pub struct Body {
    pub feet: Vec3,
    /// Vertical speed and the horizontal speed left over from pushes, blocks per tick.
    pub vel: Vec3,
    pub on_ground: bool,
}

fn hits(grid: &dyn Grid, f: Vec3) -> bool {
    let cells = |a: f64, b: f64| (a.floor() as i32)..=((b - 1e-7).floor() as i32);
    cells(f.x - HALF, f.x + HALF)
        .any(|x| cells(f.y, f.y + HEIGHT).any(|y| cells(f.z - HALF, f.z + HALF).any(|z| grid.kind(BlockPos::new(x, y, z)).is_solid())))
}

impl Body {
    pub fn at(feet: Vec3) -> Body {
        Body { feet, vel: Vec3::new(0.0, 0.0, 0.0), on_ground: true }
    }

    /// The server pushed the bot.
    pub fn push(&mut self, v: Vec3) {
        self.vel = v;
        if v.y > 0.0 {
            self.on_ground = false;
        } else if v.y == 0.0 && self.on_ground {
            // a standing player's resting downward speed: the floor is still felt this tick
            self.vel.y = -(GRAVITY * AIR_DRAG);
        }
    }

    fn slide(&mut self, grid: &dyn Grid, d: Vec3) -> bool {
        let to = Vec3::new(self.feet.x + d.x, self.feet.y + d.y, self.feet.z + d.z);
        if hits(grid, to) {
            return false;
        }
        self.feet = to;
        true
    }

    /// One tick: `walk` is the wished horizontal move, `jump` asks to jump if standing.
    pub fn step(&mut self, grid: &dyn Grid, walk: (f64, f64), jump: bool) {
        if jump && self.on_ground {
            self.vel.y = JUMP;
        }
        let vy = self.vel.y;
        self.on_ground = false;
        if vy != 0.0 && !self.slide(grid, Vec3::new(0.0, vy, 0.0)) {
            if vy < 0.0 {
                // come to rest on top of the block below
                // the highest block top swept through (a fast fall crosses several cells a tick)
                let at = |y: f64| Vec3::new(self.feet.x, y, self.feet.z);
                let top = (((self.feet.y + vy).floor() as i32 + 1)..=(self.feet.y.floor() as i32 + 1)).rev().map(f64::from).find(|&k| k <= self.feet.y && !hits(grid, at(k)) && hits(grid, at(k - 0.001)));
                let floor = top.unwrap_or((self.feet.y + vy).floor() + 1.0);
                self.feet.y = floor.min(self.feet.y);
                self.on_ground = true;
            }
            self.vel.y = 0.0;
        }
        for d in [Vec3::new(walk.0 + self.vel.x, 0.0, 0.0), Vec3::new(0.0, 0.0, walk.1 + self.vel.z)] {
            if d.x != 0.0 || d.z != 0.0 {
                self.slide(grid, d);
            }
        }
        let friction = if self.on_ground { GROUND_FRICTION } else { AIR_FRICTION };
        let small = |v: f64| if v.abs() < 0.005 { 0.0 } else { v };
        self.vel.x = small(self.vel.x * friction);
        self.vel.z = small(self.vel.z * friction);
        self.vel.y = (self.vel.y - GRAVITY) * AIR_DRAG;
    }

    /// The wished move and jump that follow `path` (cells, the first being where the bot was);
    /// passed cells are dropped from it.
    pub fn follow(&self, path: &mut Vec<Cell>, stride: f64) -> ((f64, f64), bool) {
        let here = feet_cell(self.feet);
        while let Some(&c) = path.first() {
            let t = cell_feet(c);
            let close = (t.x - self.feet.x).hypot(t.z - self.feet.z) < if path.len() > 1 { 0.3 } else { 0.1 };
            if close && (c.1 == here.1 || !self.on_ground) {
                path.remove(0);
            } else {
                break;
            }
        }
        if path.len() > 1 && path[0] == here {
            path.remove(0);
        }
        let Some(&next) = path.first() else { return ((0.0, 0.0), false) };
        let t = cell_feet(next);
        let (dx, dz) = (t.x - self.feet.x, t.z - self.feet.z);
        let d = dx.hypot(dz).max(1e-9);
        let go = stride.min(d).min(SPRINT_STEP);
        ((dx / d * go, dz / d * go), f64::from(next.1) > self.feet.y + 0.6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::{Kind, TestGrid};

    #[test]
    fn walks_jumps_up_a_block_and_lands() {
        let mut g = TestGrid::flat(64);
        g.fill((3, 64, -1), (8, 64, 1), Kind::Solid);
        let mut body = Body::at(Vec3::new(0.5, 64.0, 0.5));
        let mut path = vec![(1, 64, 0), (2, 64, 0), (3, 65, 0), (4, 65, 0)];
        for _ in 0..60 {
            let before = body.feet;
            let (walk, jump) = body.follow(&mut path, WALK_STEP);
            body.step(&g, walk, jump);
            assert!(before.horiz_dist(body.feet) <= SPRINT_STEP + 1e-9, "no speeding");
        }
        assert!(path.is_empty() && body.on_ground, "{body:?} {path:?}");
        assert!((body.feet.y - 65.0).abs() < 1e-6 && (body.feet.x - 4.5).abs() < 0.15);
    }

    #[test]
    fn knockback_moves_the_bot_and_walls_stop_it() {
        let mut g = TestGrid::flat(64);
        g.fill((2, 64, -1), (2, 66, 1), Kind::Solid);
        let mut body = Body::at(Vec3::new(0.5, 64.0, 0.5));
        body.push(Vec3::new(0.4, 0.36, 0.0));
        let mut top: f64 = 64.0;
        for _ in 0..30 {
            body.step(&g, (0.0, 0.0), false);
            top = top.max(body.feet.y);
            assert!(body.feet.x + HALF <= 2.0 + 1e-9);
        }
        assert!(top > 64.5 && body.feet.x > 1.0 && body.on_ground && (body.feet.y - 64.0).abs() < 1e-6);
    }

    #[test]
    fn a_bot_standing_still_falls_when_its_floor_is_removed() {
        let mut g = TestGrid::flat(64);
        g.fill((-2, 60, -2), (2, 63, 2), Kind::Solid);
        let mut body = Body::at(Vec3::new(0.5, 64.0, 0.5));
        for _ in 0..5 {
            body.step(&g, (0.0, 0.0), false);
        }
        assert!(body.on_ground && (body.feet.y - 64.0).abs() < 1e-9);
        g.fill((-2, 63, -2), (2, 63, 2), Kind::Air);
        g.fill((-2, 60, -2), (2, 62, 2), Kind::Air);
        for _ in 0..40 {
            body.step(&g, (0.0, 0.0), false);
        }
        assert!(body.feet.y < 60.5 && body.on_ground, "{body:?}");
    }
}
