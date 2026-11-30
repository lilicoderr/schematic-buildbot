//! The simulated mobs: they walk toward the bot and attack with the server's timings.

use super::field::{standable, Flood};
use super::grid::{Grid, TestGrid};
use super::mobs::{Hostile, MobKind, BOW_DRAW_TICKS, BOW_RANGE, FUSE_TICKS, SHIELD_WARMUP_TICKS, SWELL_CANCEL, SWELL_START};
use super::sight::{mob_sees, shield_covers};
use super::projectile::{Kind, Projectile};
use super::sim::Sim;
use crate::nav::{cell_feet, feet_cell};
use crate::world::{BlockPos, Vec3};

pub struct Actor {
    pub mob: Hostile,
    cooldown: i32,
    /// Stands still where it is (live skeletons keep their distance instead of closing in).
    pub holds: bool,
    /// Blaze: ticks left of the volley being loosed (a fireball leaves every 6).
    volley: i32,
    /// Takes no damage (tests that measure a long exchange of arrows).
    pub immortal: bool,
}

// Vanilla 1.21.1 skeleton: the bow is drawn 20 ticks (`BOW_DRAW_TICKS`), then the next draw may
// start `SKELETON_INTERVAL` ticks after the shot (40 on Easy to Normal, 20 on Hard), so a shot
// leaves every 60 (40 on Hard) ticks. The arrow leaves at 1.6 blocks per tick, aimed at the
// target's lower body plus 0.2 per block of distance upward, then gravity 0.05 per tick and
// drag 0.99 per tick act on it. The inaccuracy (spread 10 on Normal) is simulated by `spread`.
pub const SKELETON_INTERVAL: i32 = 40;
pub const ARROW_SPEED: f64 = 1.6;

/// The arrow a skeleton at `from` looses at `target` (the bot's feet).
fn loose_arrow(id: i32, from: Vec3, target: Vec3) -> Projectile {
    let pos = Vec3::new(from.x, from.y + 1.64, from.z);
    let (dx, dz) = (target.x - pos.x, target.z - pos.z);
    let dy = target.y + 0.6 - pos.y + dx.hypot(dz) * 0.2;
    let l = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-9);
    let k = ARROW_SPEED / l;
    Projectile { id, kind: Kind::Arrow, pos, vel: Vec3::new(dx * k, dy * k, dz * k) }
}

/// Vanilla inaccuracy (Normal difficulty, 10): every component of the unit aim gets a gaussian of
/// 0.075 before the speed is applied. Deterministic per arrow id so that runs repeat.
fn spread(p: &mut Projectile, id: i32) {
    let mut state = (id as u64).wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut gauss = || {
        let mut sum = 0.0;
        for _ in 0..12 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            sum += (state >> 33) as f64 / f64::from(1u32 << 31);
        }
        (sum - 6.0) * 0.075
    };
    let k = 1.0 / ARROW_SPEED;
    p.vel = Vec3::new((p.vel.x * k + gauss()) * ARROW_SPEED, (p.vel.y * k + gauss()) * ARROW_SPEED, (p.vel.z * k + gauss()) * ARROW_SPEED);
}

/// Blaze fireball speed in blocks per tick; it flies straight at the chest (no gravity).
pub const FIREBALL_SPEED: f64 = 1.0;
/// A blaze volley: three small fireballs 6 ticks apart, then the next after this many ticks.
pub const BLAZE_INTERVAL: i32 = 100;
/// Distance a blaze hovers at.
pub const BLAZE_HOVER: f64 = 4.0;

fn loose_fireball(from: Vec3, target: Vec3) -> Projectile {
    let pos = Vec3::new(from.x, from.y + 1.0, from.z);
    let (dx, dy, dz) = (target.x - pos.x, target.y + 1.0 - pos.y, target.z - pos.z);
    let k = FIREBALL_SPEED / (dx * dx + dy * dy + dz * dz).sqrt().max(1e-9);
    Projectile { id: 0, kind: Kind::Fireball, pos, vel: Vec3::new(dx * k, dy * k, dz * k) }
}

/// Fly every arrow one tick; arrows that hit the bot do damage (the shield may stop them).
fn fly(sim: &mut Sim) {
    let feet = sim.body.feet;
    let mut hits = Vec::new();
    let arrows = std::mem::take(&mut sim.flying);
    for (mut p, age) in arrows {
        let before = p.pos;
        let mut gone = age > 120;
        for i in 1..=4 {
            let f = f64::from(i) / 4.0;
            let q = Vec3::new(before.x + p.vel.x * f, before.y + p.vel.y * f, before.z + p.vel.z * f);
            let block = BlockPos::new(q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
            if crate::survival::combat::grid::Grid::kind(&sim.grid, block).is_solid() || q.y < f64::from(sim.grid.floor) {
                gone = true;
                break;
            }
            let inside = (q.x - feet.x).abs() < 0.55 && (q.z - feet.z).abs() < 0.55 && q.y > feet.y - 0.25 && q.y < feet.y + 2.05;
            if inside {
                hits.push((before, if p.kind == Kind::Fireball { 5.0 } else { 4.0 }));
                gone = true;
                break;
            }
        }
        if !gone {
            p.pos = Vec3::new(before.x + p.vel.x, before.y + p.vel.y, before.z + p.vel.z);
            if p.kind == Kind::Arrow {
                p.vel = Vec3::new(p.vel.x * 0.99, p.vel.y * 0.99 - 0.05, p.vel.z * 0.99);
            }
            sim.flying.push((p, age + 1));
        }
    }
    for (source, raw) in hits {
        damage(sim, source, raw, false);
    }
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
        Actor { mob, cooldown: 0, holds: false, volley: 0, immortal: false }
    }

    /// Start the bow cooldown at an index-dependent point of its cycle.
    pub fn stagger(&mut self, i: i32) {
        if self.mob.kind() == MobKind::Skeleton {
            self.cooldown = (i * 7) % SKELETON_INTERVAL;
        }
    }

    /// An arrow hit; true when it kills.
    pub fn shot(&mut self, damage: f32) -> bool {
        if self.immortal {
            return false;
        }
        self.mob.health -= damage;
        self.mob.health <= 0.0
    }

    /// A full-charge sword hit; true when it kills. Sprinting adds knockback.
    pub fn hurt(&mut self, grid: &TestGrid, from: Vec3, sprint: bool) -> bool {
        if self.immortal {
            return false;
        }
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
    if !push {
        println!("HIT t{} shield_ticks {} yaw {:.0} source ({:.1},{:.1}) bot ({:.1},{:.1}) decision {:?}", sim.last.0, sim.shield_ticks, sim.yaw, source.x, source.z, sim.body.feet.x, sim.body.feet.z, sim.last.1);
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
    let mut shots = Vec::new();
    for (i, a) in sim.mobs.iter_mut().enumerate() {
        a.cooldown -= 1;
        let kind = a.mob.kind();
        let sees = mob_sees(&sim.grid, &a.mob, feet);
        let d = a.mob.pos.horiz_dist(feet);
        let walks;
        match kind {
            MobKind::Other(crate::data::entities::BLAZE) => {
                // a blaze hovers within sight and looses a volley of three fireballs
                walks = !a.holds && !(sees && d <= BLAZE_HOVER);
                if a.volley > 0 {
                    a.volley -= 1;
                    if a.volley % 6 == 0 {
                        shots.push(loose_fireball(a.mob.pos, feet));
                    }
                } else if a.cooldown <= 0 && sees && d < 48.0 {
                    (a.volley, a.cooldown) = (12, BLAZE_INTERVAL);
                    shots.push(loose_fireball(a.mob.pos, feet));
                }
            }
            MobKind::Zombie | MobKind::Spider | MobKind::Other(_) => {
                if a.cooldown <= 0 && sees && a.mob.in_melee_of(feet, 0.0) {
                    a.cooldown = 20;
                    hits.push((a.mob.pos, if kind == MobKind::Zombie { 3.0 } else { 2.0 }, true));
                }
                walks = d > 0.9;
            }
            MobKind::Skeleton => {
                walks = !a.holds && !(sees && d < BOW_RANGE);
                if !sees || d >= BOW_RANGE {
                    (a.mob.drawing, a.mob.draw_ticks) = (false, 0);
                } else if a.cooldown <= 0 {
                    a.mob.draw_ticks = if a.mob.drawing { a.mob.draw_ticks + 1 } else { 0 };
                    a.mob.drawing = true;
                    if a.mob.draw_ticks >= BOW_DRAW_TICKS {
                        shots.push(loose_arrow(0, a.mob.pos, feet));
                        (a.mob.drawing, a.mob.draw_ticks) = (false, 0);
                        a.cooldown = SKELETON_INTERVAL;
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
    // arrows loosed this tick start to fly next tick
    fly(sim);
    for mut p in shots {
        sim.next_arrow += 1;
        p.id = sim.next_arrow;
        if p.kind == Kind::Arrow {
            let id = p.id;
            spread(&mut p, id);
        }
        sim.flying.push((p, 0));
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
