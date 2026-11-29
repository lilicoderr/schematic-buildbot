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

/// The wiki's site list (vanilla gets (-42, -1) from float error in `floor(42 sin t)`).
const SITES: [(i32, i32); 10] = [(42, 0), (33, 24), (12, 39), (-13, 39), (-34, 24), (-42, -1), (-34, -25), (-13, -40), (12, -40), (33, -25)];

/// The ten spike sites on the ring, at the coordinates the wiki lists (`floor(42 cos/sin)`), with
/// `order[i]` the rank (0 shortest .. 9 tallest) the site got: the server shuffles the heights
/// per world (wiki "End spike"), so nothing may rely on where a tall or caged one stands.
/// Rank r has radius `2 + r/3` and top `76 + 3r`; ranks 1 and 2 carry the cage.
pub fn spikes_with(order: [i32; 10]) -> Vec<Spike> {
    (0..10)
        .map(|i: i32| {
            let a = f64::from(i) * std::f64::consts::TAU / 10.0;
            let r = order[i as usize];
            let (cx, cz) = SITES[i as usize];
            let _ = a;
            Spike { cx, cz, radius: 2 + r / 3, top: 76 + r * 3, caged: r == 1 || r == 2 }
        })
        .collect()
}

/// Heights in ring order (the simplest assignment).
pub fn spikes() -> Vec<Spike> {
    spikes_with([0, 1, 2, 3, 4, 5, 6, 7, 8, 9])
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

    /// The cage (vanilla: 73 bars): a 5x5 ring three high from the bedrock level up, and a roof of
    /// 25 above it.
    pub fn cage(&self) -> Vec<BlockPos> {
        let mut v = Vec::new();
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                if dx.abs() == 2 || dz.abs() == 2 {
                    for dy in 0..=2 {
                        v.push(BlockPos::new(self.cx + dx, self.top + dy, self.cz + dz));
                    }
                }
                v.push(BlockPos::new(self.cx + dx, self.top + 3, self.cz + dz));
            }
        }
        v
    }

    /// The spike a crystal stands on, read off its position (the entity floats on the bedrock
    /// block, which is the pillar's top). Radius and cage are not known from the position.
    pub fn of(crystal: Vec3) -> Option<Spike> {
        Some(Spike { cx: crystal.x.floor() as i32, cz: crystal.z.floor() as i32, radius: 0, top: crystal.y.round() as i32 - 1, caged: false })
    }

    /// The same pillar (the crystal's column).
    pub fn same_site(&self, o: &Spike) -> bool {
        (self.cx, self.cz) == (o.cx, o.cz)
    }
}

use super::{endermen, void, Crystal, EndAct, Obs};
use crate::survival::combat::grid::Grid;
use crate::survival::combat::ranged::{arrow_speed, solve, FULL_DRAW};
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
        if arc_clear(o.grid, e, &a, s, c.centre()) {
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
        dy == 3 || ((0..=2).contains(&dy) && (dx.abs() == 2 || dz.abs() == 2))
    }
}

/// The arrow's arc from `eye` is free of solid blocks until it is within a block of `target`.
/// (`ranged::path_clear` flies whole ticks, and a fast arrow overshoots a crystal inside a cage:
/// it would then count the far wall of bars.)
pub fn arc_clear(grid: &dyn Grid, eye: Vec3, aim: &crate::survival::combat::ranged::Aim, speed: f64, target: Vec3) -> bool {
    use crate::survival::combat::ranged::{launch_dir, DRAG, GRAVITY};
    let mut v = launch_dir(aim.yaw, aim.pitch, speed);
    let mut p = eye;
    for _ in 0..(aim.flight.ceil() as i32 + 1).max(1) {
        let n = Vec3::new(p.x + v.x, p.y + v.y, p.z + v.z);
        let steps = (p.dist(n) / 0.25).ceil().max(1.0) as i32;
        for i in 1..=steps {
            let f = f64::from(i) / f64::from(steps);
            let q = Vec3::new(p.x + (n.x - p.x) * f, p.y + (n.y - p.y) * f, p.z + (n.z - p.z) * f);
            if q.dist(target) < 1.0 {
                return true;
            }
            if grid.kind(BlockPos::new(q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32)).is_solid() {
                return false;
            }
        }
        p = n;
        v = Vec3::new(v.x * DRAG, v.y * DRAG - GRAVITY, v.z * DRAG);
    }
    false
}
