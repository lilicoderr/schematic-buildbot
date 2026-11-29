//! The simulated mobs: they walk toward the bot and attack with the server's timings.

use super::field::{standable, Flood};
use super::grid::TestGrid;
use super::mobs::{Hostile, MobKind, BOW_DRAW_TICKS, BOW_RANGE, FUSE_TICKS, SHIELD_WARMUP_TICKS, SWELL_CANCEL, SWELL_START};
use super::sight::{mob_sees, shield_covers};
use super::sim::Sim;
use crate::nav::{cell_feet, feet_cell};
use crate::world::{BlockPos, Vec3};

/// How far from the aimed spot a player's box is still hit.
const ARROW_MISS: f64 = 0.7;

pub struct Actor {
    pub mob: Hostile,
    pub cooldown: i32,
    /// Ticks until a loosed arrow arrives, and where it was aimed.
    arrow: Option<(i32, Vec3)>,
}

/// Move `pos` by (dx, dz) when the bot-sized column there can be stood in.
fn shift(grid: &TestGrid, pos: &mut Vec3, dx: f64, dz: f64) {
    let to = Vec3::new(pos.x + dx, pos.y, pos.z + dz);
    if standable(grid, feet_cell(to)) {
        *pos = to;
    }
}

impl Actor {
    pub fn new(mob: Hostile) -> Actor {
        Actor { mob, cooldown: 0, arrow: None }
    }

    /// Whether the mob's body is in the block at `at`.
    pub fn occupies(&self, at: BlockPos) -> bool {
        let (p, w) = (self.mob.pos, self.mob.half_width());
        let over = |c: f64, b: i32| c + w > f64::from(b) && c - w < f64::from(b + 1);
        over(p.x, at.x) && over(p.z, at.z) && p.y < f64::from(at.y + 1) && p.y + self.mob.height() > f64::from(at.y)
    }

    /// A full-charge hit of `weapon` damage; true when it kills. Sprinting adds knockback.
    pub fn hurt(&mut self, grid: &TestGrid, from: Vec3, sprint: bool, weapon: f64) -> bool {
        let armour = if self.mob.kind() == MobKind::Zombie { 0.93 } else { 1.0 };
        self.mob.health -= (weapon * armour) as f32;
        let (dx, dz) = (self.mob.pos.x - from.x, self.mob.pos.z - from.z);
        let d = dx.hypot(dz).max(1e-9);
        for _ in 0..if sprint { 8 } else { 4 } {
            shift(grid, &mut self.mob.pos, dx / d * 0.25, dz / d * 0.25);
        }
        self.mob.health <= 0.0
    }
}

/// Damage from `source`, unless the raised shield faces it.
fn damage(sim: &mut Sim, source: Vec3, raw: f64, push: bool) {
    if sim.shield_ticks >= SHIELD_WARMUP_TICKS as u32 && shield_covers(sim.body.feet, sim.yaw, source) {
        return;
    }
    let raw = if sim.hard { raw * 1.5 } else { raw };
    // the server's protection after a hit: while over half of it lasts, only what a harder
    // blow adds gets through, without knockback
    let fresh = sim.immune <= 10;
    if !fresh && raw <= sim.last_hit {
        return;
    }
    let (raw, push) = if fresh {
        (sim.immune, sim.last_hit) = (20, raw);
        (raw, push)
    } else {
        (raw - std::mem::replace(&mut sim.last_hit, raw), false)
    };
    let a = f64::from(sim.me.armor_points.min(20));
    sim.health -= raw * (1.0 - (a - 4.0 * raw / 8.0).max(a / 5.0) / 25.0);
    if push {
        let (dx, dz) = (sim.body.feet.x - source.x, sim.body.feet.z - source.z);
        let d = dx.hypot(dz).max(1e-9);
        // as in vanilla, only a player on the ground is also lifted
        let up = if sim.body.on_ground { 0.36 } else { sim.body.vel.y };
        sim.body.push(Vec3::new(dx / d * 0.35, up, dz / d * 0.35));
    }
}

/// One server tick for every mob.
pub fn act(sim: &mut Sim) {
    sim.immune = sim.immune.saturating_sub(1);
    let feet = sim.body.feet;
    let paths = Flood::run(&sim.grid, feet_cell(feet), 40, &|_| true);
    let mut hits: Vec<(Vec3, f64, bool)> = Vec::new();
    let mut gone = Vec::new();
    for (i, a) in sim.mobs.iter_mut().enumerate() {
        a.cooldown -= 1;
        let kind = a.mob.kind();
        let sees = mob_sees(&sim.grid, &a.mob, feet);
        let d = a.mob.pos.horiz_dist(feet);
        let walks;
        match kind {
            MobKind::Zombie | MobKind::Spider => {
                if a.cooldown <= 0 && sees && a.mob.in_melee_of(feet, 0.0) {
                    a.cooldown = 20;
                    hits.push((a.mob.pos, if kind == MobKind::Zombie { 3.0 } else { 2.0 }, true));
                }
                walks = d > 0.9;
            }
            MobKind::Skeleton => {
                walks = !(sees && d < BOW_RANGE);
                if let Some((left, aim)) = a.arrow {
                    a.arrow = (left > 1).then_some((left - 1, aim));
                    if left <= 1 {
                        a.mob.drawing = false;
                        // aimed where the bot stood at the shot: one that moved on is missed
                        if sees && feet.horiz_dist(aim) < ARROW_MISS {
                            hits.push((a.mob.pos, 4.0, false));
                        }
                    }
                } else if walks {
                    (a.mob.drawing, a.mob.draw_ticks) = (false, 0);
                } else if a.cooldown <= 0 {
                    a.mob.draw_ticks = if a.mob.drawing { a.mob.draw_ticks + 1 } else { 0 };
                    a.mob.drawing = true;
                    if a.mob.draw_ticks >= BOW_DRAW_TICKS {
                        a.arrow = Some(((d / 1.6).ceil() as i32 + 1, feet));
                        a.cooldown = if sim.hard { 20 } else { 40 };
                    }
                }
            }
            MobKind::Creeper => {
                if sees && d < SWELL_START {
                    a.mob.swelling = true;
                } else if !sees || d > SWELL_CANCEL {
                    a.mob.swelling = false;
                }
                a.mob.swell_ticks = (a.mob.swell_ticks + if a.mob.swelling { 1 } else { -1 }).clamp(0, FUSE_TICKS);
                walks = !a.mob.swelling;
                if a.mob.swell_ticks >= FUSE_TICKS {
                    let f = if sees { (1.0 - a.mob.pos.dist(feet) / 6.0).max(0.0) } else { 0.0 };
                    if f > 0.0 {
                        hits.push((a.mob.pos, (f * f + f) / 2.0 * 42.0 + 1.0, true));
                    }
                    sim.blasts += 1;
                    gone.push(i);
                }
            }
        }
        if walks {
            // downhill on the walking distance to the bot, straight at it when close
            let here = feet_cell(a.mob.pos);
            let next = paths.dist(here).filter(|n| *n > 1).map(|_| cell_feet(paths.seen[&here].1));
            let to = next.unwrap_or(feet);
            let (dx, dz) = (to.x - a.mob.pos.x, to.z - a.mob.pos.z);
            let len = dx.hypot(dz).max(1e-9);
            let step = (kind.speed() / 20.0).min(len);
            shift(&sim.grid, &mut a.mob.pos, dx / len * step, 0.0);
            shift(&sim.grid, &mut a.mob.pos, 0.0, dz / len * step);
        }
    }
    for i in gone.into_iter().rev() {
        sim.mobs.remove(i);
    }
    for (source, raw, push) in hits {
        // arrows (the only hits without a push) do 3 to 5 before difficulty
        let raw = if push { raw } else { sim.rng.between(2.6, 4.6).ceil() };
        damage(sim, source, raw, push);
    }
    // mobs do not stand inside one another
    for i in 0..sim.mobs.len() {
        for j in 0..i {
            let (p, q) = (sim.mobs[i].mob.pos, sim.mobs[j].mob.pos);
            let (dx, dz) = (p.x - q.x, p.z - q.z);
            let d = dx.hypot(dz);
            if d < 0.6 && d > 1e-6 {
                shift(&sim.grid, &mut sim.mobs[i].mob.pos, dx / d * 0.05, dz / d * 0.05);
            }
        }
    }
}
