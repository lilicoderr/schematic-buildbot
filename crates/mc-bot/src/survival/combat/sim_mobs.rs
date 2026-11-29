//! The simulated mobs: they walk toward the bot and attack with the server's timings.

use super::field::{standable, Flood};
use super::grid::{Grid, TestGrid};
use super::mobs::{Hostile, MobKind, BOW_DRAW_TICKS, BOW_RANGE, FUSE_TICKS, SHIELD_WARMUP_TICKS, SWELL_CANCEL, SWELL_START};
use super::sight::{mob_sees, shield_covers};
use super::sim::Sim;
use crate::nav::{cell_feet, feet_cell};
use crate::world::Vec3;

pub struct Actor {
    pub mob: Hostile,
    cooldown: i32,
    /// Ticks until a loosed arrow arrives.
    arrow: Option<i32>,
    /// Where the bot stood when the arrow was loosed: an arrow flies straight on.
    aim: Vec3,
}

/// Move `pos` by (dx, dz) when the bot-sized column there can be stood in.
fn shift(grid: &TestGrid, pos: &mut Vec3, dx: f64, dz: f64) {
    let to = Vec3::new(pos.x + dx, pos.y, pos.z + dz);
    if standable(grid, feet_cell(to)) {
        *pos = to;
    }
}

/// A spider beside a wall climbs it toward the bot, as far as the cells it climbs through are free.
fn climb(grid: &TestGrid, pos: &mut Vec3, feet: Vec3) {
    use crate::world::BlockPos;
    if pos.horiz_dist(feet) > 1.9 || feet.y <= pos.y + 0.05 {
        return;
    }
    let (cx, cz) = (pos.x.floor() as i32, pos.z.floor() as i32);
    let at = |y: f64| grid.kind(BlockPos::new(cx, y.floor() as i32, cz)).is_solid();
    let wall = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| grid.kind(BlockPos::new(cx + d.0, pos.y.floor() as i32, cz + d.1)).is_solid());
    let up = (pos.y + 0.1).min(feet.y);
    if wall && !at(up) && !at(up + 0.85) {
        pos.y = up;
    }
}

impl Actor {
    pub fn new(mob: Hostile) -> Actor {
        Actor { mob, cooldown: 0, arrow: None, aim: Vec3::new(0.0, 0.0, 0.0) }
    }

    /// An arrow hit; true when it kills.
    pub fn shot(&mut self, damage: f32) -> bool {
        self.mob.health -= damage;
        self.mob.health <= 0.0
    }

    /// A full-charge sword hit; true when it kills. Sprinting adds knockback.
    pub fn hurt(&mut self, grid: &TestGrid, from: Vec3, sprint: bool) -> bool {
        self.mob.health -= if self.mob.kind() == MobKind::Zombie { 5.6 } else { 6.0 };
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
        if let Some(s) = sim.wear.shield.as_mut() {
            s.left -= super::supply::shield_wear(raw as f32);
            if s.left <= 0 {
                (sim.wear.shield, sim.me.shield) = (None, false);
            }
        }
        return;
    }
    let a = f64::from(sim.me.armor_points.min(20));
    let loss = raw * (1.0 - (a - 4.0 * raw / 8.0).max(a / 5.0) / 25.0);
    sim.health -= loss;
    if let Some(a) = sim.wear.armor.as_mut() {
        a.left -= 1;
        if a.left <= 0 {
            sim.wear.armor = None;
            sim.me.armor_points = sim.me.armor_points * 3 / 4;
        }
    }
    sim.taken += loss;
    sim.arrow_hits += u32::from(!push);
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
            MobKind::Zombie | MobKind::Spider | MobKind::Other(_) => {
                if a.cooldown <= 0 && sees && a.mob.in_melee_of(feet, 0.0) {
                    a.cooldown = 20;
                    hits.push((a.mob.pos, if kind == MobKind::Zombie { 3.0 } else { 2.0 }, true));
                }
                walks = d > 0.9;
            }
            MobKind::Skeleton => {
                walks = !(sees && d < BOW_RANGE);
                if let Some(left) = a.arrow {
                    a.arrow = (left > 1).then_some(left - 1);
                    if left <= 1 {
                        a.mob.drawing = false;
                        if sees && feet.horiz_dist(a.aim) < 0.8 {
                            hits.push((a.mob.pos, 4.0, false));
                        }
                    }
                } else if walks {
                    (a.mob.drawing, a.mob.draw_ticks) = (false, 0);
                } else if a.cooldown <= 0 {
                    a.mob.draw_ticks = if a.mob.drawing { a.mob.draw_ticks + 1 } else { 0 };
                    a.mob.drawing = true;
                    if a.mob.draw_ticks >= BOW_DRAW_TICKS {
                        a.arrow = Some((d / 1.6).ceil() as i32 + 1);
                        a.cooldown = 40;
                        a.aim = feet;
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
        if kind == MobKind::Spider {
            climb(&sim.grid, &mut a.mob.pos, feet);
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
    // lava burns what stands in it
    for a in &mut sim.mobs {
        if sim.grid.kind(crate::world::BlockPos::new(a.mob.pos.x.floor() as i32, a.mob.pos.y.floor() as i32, a.mob.pos.z.floor() as i32)) == super::grid::Kind::Hazard {
            a.mob.health -= 1.0;
        }
    }
    for i in gone.into_iter().rev() {
        sim.mobs.remove(i);
    }
    sim.mobs.retain(|a| a.mob.health > 0.0);
    for (source, raw, push) in hits {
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
