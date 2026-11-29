//! Caged crystals: tower up beside the pillar (never fly), dig a hole in the bars, come down,
//! tower up again outside the blast and shoot through the hole.

use super::crystals::{Spike, SAFE_BLAST};
use super::{endermen, EndAct, Obs};
use crate::survival::combat::ranged::{arrow_speed, solve, FULL_DRAW};
use crate::survival::combat::sight::eye;
use crate::world::{BlockPos, Vec3};

/// Block reach for digging.
const REACH: f64 = 4.5;
/// Horizontal distance of the near tower from the pillar's centre.
const NEAR: f64 = 5.0;
/// The far tower is outside the blast.
const FAR: f64 = SAFE_BLAST + 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Near,
    Break,
    Down,
    Far,
}

#[derive(Debug, Clone)]
pub struct CageJob {
    pub spike: Spike,
    pub stage: Stage,
    /// Standing height on the island where the current tower started.
    pub ground: Option<i32>,
}

fn outward(s: &Spike) -> (f64, f64) {
    let n = f64::from(s.cx).hypot(f64::from(s.cz)).max(1.0);
    (f64::from(s.cx) / n, f64::from(s.cz) / n)
}

/// The tower column's block centre at `dist` from the pillar centre.
pub fn tower_at(s: &Spike, dist: f64) -> Vec3 {
    let (ux, uz) = outward(s);
    Vec3::new((f64::from(s.cx) + 0.5 + ux * dist).floor() + 0.5, 0.0, (f64::from(s.cz) + 0.5 + uz * dist).floor() + 0.5)
}

/// The bar cells in the way of a sight line from the near tower top to the crystal: where
/// the hole goes (the cage cells on the ray at the two bar heights).
pub fn hole(o: &Obs, s: &Spike, from: Vec3) -> Vec<BlockPos> {
    let target = s.centre();
    let mut v: Vec<BlockPos> = Vec::new();
    for i in 0..=80 {
        let f = f64::from(i) / 80.0;
        let p = Vec3::new(from.x + (target.x - from.x) * f, from.y + (target.y - from.y) * f, from.z + (target.z - from.z) * f);
        let b = BlockPos::new(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        // the arrow drops on its way and the ray has width, more so on a diagonal: the cells around
        // the ray too (never the roof)
        for (dx, dy, dz) in [(0, 0, 0), (0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (1, 1, 0), (-1, 1, 0), (0, 1, 1), (0, 1, -1)] {
            let c = BlockPos::new(b.x + dx, b.y + dy, b.z + dz);
            if c.y < s.top + 3 && s.in_cage(c) && o.grid.kind(c).is_solid() && !v.contains(&c) {
                v.push(c);
            }
        }
    }
    v
}

impl CageJob {
    pub fn new(spike: Spike) -> CageJob {
        CageJob { spike, stage: Stage::Near, ground: None }
    }

    fn gone(&self, o: &Obs) -> bool {
        !o.crystals.iter().any(|c| Spike::of(c.pos).is_some_and(|s| s.same_site(&self.spike)))
    }

    /// The crystal is gone and the bot is back on the ground.
    pub fn done(&self, o: &Obs) -> bool {
        self.gone(o) && self.ground.is_none_or(|g| o.feet.y <= f64::from(g) + 0.5)
    }

    /// Climb the tower at `col` to standing height `y`: walk to the column, then jump and place.
    fn climb(&self, o: &Obs, col: Vec3, y: i32) -> Option<EndAct> {
        if o.feet.horiz_dist(col) > 0.3 && o.feet.y < f64::from(y) - 0.5 {
            return Some(EndAct::Walk { to: col });
        }
        if o.feet.y < f64::from(y) - 0.05 {
            if o.blocks <= 0 {
                return Some(EndAct::Idle);
            }
            return Some(EndAct::Rise { place: BlockPos::new(o.feet.x.floor() as i32, o.feet.y.floor() as i32, o.feet.z.floor() as i32) });
        }
        None
    }

    pub fn step(&mut self, o: &Obs) -> EndAct {
        let s = self.spike;
        let top = s.top;
        if self.gone(o) {
            self.stage = Stage::Down;
        }
        if self.ground.is_none() && matches!(self.stage, Stage::Near | Stage::Far) {
            self.ground = Some(o.feet.y.round() as i32);
        }
        match self.stage {
            Stage::Near => {
                let col = tower_at(&s, NEAR);
                match self.climb(o, col, top) {
                    Some(a) => a,
                    None => {
                        self.stage = Stage::Break;
                        EndAct::Idle
                    }
                }
            }
            Stage::Break => {
                let cells = hole(o, &s, Vec3::new(o.feet.x, f64::from(top) + 1.6, o.feet.z));
                let Some(b) = cells.into_iter().min_by(|a, b| eye(o.feet).dist(a.center()).total_cmp(&eye(o.feet).dist(b.center()))) else {
                    self.stage = Stage::Down;
                    return EndAct::Idle;
                };
                if eye(o.feet).dist(b.center()) > REACH {
                    self.stage = Stage::Down;
                    return EndAct::Idle;
                }
                EndAct::Break { at: b }
            }
            Stage::Down => {
                match self.ground {
                    // only dig from solid footing: mid-fall the block below is the next one down
                    Some(g) if o.feet.y > f64::from(g) + 0.5 && !o.on_ground => EndAct::Idle,
                    Some(g) if o.feet.y > f64::from(g) + 0.5 => EndAct::Break { at: BlockPos::new(o.feet.x.floor() as i32, o.feet.y.floor() as i32 - 1, o.feet.z.floor() as i32) },
                    _ => {
                        self.ground = None;
                        self.stage = Stage::Far;
                        EndAct::Idle
                    }
                }
            }
            Stage::Far => {
                let col = tower_at(&s, FAR);
                if let Some(a) = self.climb(o, col, top) {
                    return a;
                }
                self.shoot(o)
            }
        }
    }

    fn shoot(&self, o: &Obs) -> EndAct {
        let (e, target) = (eye(o.feet), self.spike.centre());
        let Some(speed) = arrow_speed(FULL_DRAW) else { return EndAct::Idle };
        let Some(a) = solve(e, target, Vec3::new(0.0, 0.0, 0.0), speed) else { return EndAct::Idle };
        if o.arrows <= 0 || !super::crystals::arc_clear(o.grid, e, &a, speed, target) || o.feet.dist(target) < SAFE_BLAST {
            return EndAct::Idle;
        }
        if endermen::any_stare(o.grid, o.feet, a.yaw, a.pitch, o.enders, o.helmet) {
            return EndAct::Hold { face: Vec3::new(o.feet.x, o.feet.y - 1.0, o.feet.z) };
        }
        EndAct::Shoot { yaw: a.yaw, pitch: a.pitch, release: o.drawn >= FULL_DRAW }
    }
}


impl CageJob {
    /// An open crystal no ground spot can see: only the far tower and the shot.
    pub fn tower(spike: Spike) -> CageJob {
        CageJob { spike, stage: Stage::Far, ground: None }
    }
}
