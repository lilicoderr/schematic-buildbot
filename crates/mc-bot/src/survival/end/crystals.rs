//! The ten obsidian pillars and their end crystals (two are caged in iron bars): where they
//! stand and how to destroy each one without flying and without standing in the blast.

use crate::world::{BlockPos, Vec3};

/// Pillar ring radius from the world origin.
pub const RING: f64 = 42.0;
/// A crystal's explosion (power 6) is harmless beyond this distance (damage radius 12).
pub const SAFE_BLAST: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spike {
    pub cx: i32,
    pub cz: i32,
    pub radius: i32,
    /// Top of the obsidian (the bedrock base is at this y; the crystal floats one above).
    pub top: i32,
    pub caged: bool,
}

/// Vanilla layout: `EndSpike(x, z, 2 + i/3, 76 + i*3, i == 1 || i == 2)` on a ring of 42.
pub fn spikes() -> Vec<Spike> {
    (0..10)
        .map(|i: i32| {
            let a = f64::from(i) * std::f64::consts::TAU / 10.0;
            Spike {
                cx: (RING * a.cos()).floor() as i32,
                cz: (RING * a.sin()).floor() as i32,
                radius: 2 + i / 3,
                top: 76 + i * 3,
                caged: i == 1 || i == 2,
            }
        })
        .collect()
}

impl Spike {
    /// The crystal entity's position.
    pub fn crystal_pos(&self) -> Vec3 {
        Vec3::new(f64::from(self.cx) + 0.5, f64::from(self.top) + 1.0, f64::from(self.cz) + 0.5)
    }

    /// The middle of the crystal's hit box.
    pub fn centre(&self) -> Vec3 {
        Vec3::new(f64::from(self.cx) + 0.5, f64::from(self.top) + 2.0, f64::from(self.cz) + 0.5)
    }

    /// The cage: a 5x5 ring of bars two high around the crystal, roofed one above its top.
    pub fn cage(&self) -> Vec<BlockPos> {
        let mut v = Vec::new();
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                let edge = dx.abs() == 2 || dz.abs() == 2;
                if edge {
                    v.push(BlockPos::new(self.cx + dx, self.top + 1, self.cz + dz));
                    v.push(BlockPos::new(self.cx + dx, self.top + 2, self.cz + dz));
                }
                v.push(BlockPos::new(self.cx + dx, self.top + 3, self.cz + dz));
            }
        }
        v
    }

    /// The spike a crystal stands on.
    pub fn of(crystal: Vec3) -> Option<Spike> {
        spikes().into_iter().find(|s| (f64::from(s.cx) + 0.5 - crystal.x).hypot(f64::from(s.cz) + 0.5 - crystal.z) < 1.5)
    }
}

use super::{endermen, void, Crystal, EndAct, Obs};
use crate::survival::combat::grid::Grid;
use crate::survival::combat::ranged::{arrow_speed, path_clear, solve, FULL_DRAW};
use crate::survival::combat::sight::{clear, eye};

/// Farthest bow shot at a crystal.
const SHOT_RANGE: f64 = 36.0;

/// Height of the first solid block at or below `from` at the column, as a standing y.
pub fn ground_y(grid: &dyn Grid, x: i32, z: i32, from: i32) -> Option<i32> {
    (from - 12..=from).rev().find(|&y| grid.kind(BlockPos::new(x, y - 1, z)).is_solid() && !grid.kind(BlockPos::new(x, y, z)).is_solid())
}

/// A standing spot on a ring around `target` with a clear sight line to it, safe from the blast
/// and the void edge; the nearest one to `feet`.
pub fn firing_spot(o: &Obs, target: Vec3) -> Option<Vec3> {
    let mut best: Option<(f64, Vec3)> = None;
    for r in [SAFE_BLAST + 3.0, SAFE_BLAST + 8.0, SAFE_BLAST + 14.0] {
        for k in 0..24 {
            let a = f64::from(k) * std::f64::consts::TAU / 24.0;
            let (x, z) = (target.x + a.cos() * r, target.z + a.sin() * r);
            let Some(y) = ground_y(o.grid, x.floor() as i32, z.floor() as i32, o.feet.y.floor() as i32 + 3) else { continue };
            let p = Vec3::new(x.floor() + 0.5, f64::from(y), z.floor() + 0.5);
            if !void::safe_stand(o.grid, p, void::EDGE_MARGIN) || !clear(o.grid, eye(p), target) {
                continue;
            }
            let d = o.feet.dist(p);
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// One step toward destroying an open crystal with the bow.
pub fn shoot_open(o: &Obs, c: &Crystal) -> EndAct {
    if o.arrows <= 0 || !o.has_bow {
        return EndAct::Idle;
    }
    let (e, d) = (eye(o.feet), o.feet.dist(c.centre()));
    let aim = arrow_speed(FULL_DRAW).and_then(|s| solve(e, c.centre(), Vec3::new(0.0, 0.0, 0.0), s).map(|a| (a, s)));
    if let Some((a, s)) = aim.filter(|_| (SAFE_BLAST..=SHOT_RANGE).contains(&d)) {
        if path_clear(o.grid, e, &a, s) {
            if endermen::any_stare(o.grid, o.feet, a.yaw, a.pitch, o.enders, o.helmet) {
                return EndAct::Hold { face: Vec3::new(o.feet.x, o.feet.y - 1.0, o.feet.z) };
            }
            return EndAct::Shoot { yaw: a.yaw, pitch: a.pitch, release: o.drawn >= FULL_DRAW };
        }
    }
    match firing_spot(o, c.centre()) {
        Some(to) => EndAct::Walk { to },
        None => EndAct::Idle,
    }
}

impl Spike {
    /// `p` is a bar of this spike's cage (the same set as [`Spike::cage`], without allocating).
    pub fn in_cage(&self, p: BlockPos) -> bool {
        let (dx, dz, dy) = (p.x - self.cx, p.z - self.cz, p.y - self.top);
        if dx.abs() > 2 || dz.abs() > 2 {
            return false;
        }
        dy == 3 || ((dy == 1 || dy == 2) && (dx.abs() == 2 || dz.abs() == 2))
    }
}
