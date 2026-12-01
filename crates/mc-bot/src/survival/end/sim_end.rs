//! A simplified End for tests: an end-stone island in the void, ten obsidian pillars with
//! crystals (two caged), a scripted dragon (circle, land, perch, take off), breath clouds,
//! endermen and a bot body. Not the real server; enough to check the decisions end to end.

use super::crystals::{spikes_with, Spike};

/// A shuffled height assignment, as a real world has (the server randomises it).
pub const ORDER: [i32; 10] = [3, 8, 0, 5, 9, 1, 6, 2, 7, 4];
use super::{endermen, Cloud, Crystal, DragonSeen, EndAct, Obs};
use crate::survival::combat::grid::{Grid, Kind};
use crate::survival::combat::projectile::Projectile;
use crate::survival::combat::ranged::{launch_dir, GRAVITY, DRAG};
use crate::survival::moves::bridge::{Act, Bridge, Mode, Opts, Stop};
use crate::survival::moves::phys::{click_point, Rig};
use crate::world::{BlockPos, Vec3};
use std::collections::HashMap;

/// Standing height on the island.
pub const GROUND: i32 = 64;
pub const ISLAND_RADIUS: f64 = 75.0;

pub struct EndGrid {
    pub spikes: Vec<Spike>,
    /// Placed (Solid) and dug (Air) blocks.
    pub edits: HashMap<BlockPos, Kind>,
    /// The main island and the pillars exist (off: only the edits, for a scenario built by hand).
    pub island: bool,
}

impl EndGrid {
    pub fn new() -> EndGrid {
        EndGrid { spikes: spikes_with(ORDER), edits: HashMap::new(), island: true }
    }

    /// Nothing natural at all: the void, with only the blocks a scenario places.
    pub fn blank() -> EndGrid {
        EndGrid { spikes: Vec::new(), edits: HashMap::new(), island: false }
    }

    fn natural(&self, p: BlockPos) -> Kind {
        let (x, z) = (f64::from(p.x) + 0.5, f64::from(p.z) + 0.5);
        if self.island && p.y < GROUND && p.y >= GROUND - 4 && x.hypot(z) < ISLAND_RADIUS {
            return Kind::Solid;
        }
        for s in &self.spikes {
            let r = (x - f64::from(s.cx) - 0.5).hypot(z - f64::from(s.cz) - 0.5);
            if p.y >= GROUND - 4 && p.y <= s.top && r <= f64::from(s.radius) + 0.5 {
                return Kind::Solid;
            }
            if s.caged && s.in_cage(p) {
                return Kind::Solid;
            }
        }
        Kind::Air
    }
}

impl Grid for EndGrid {
    fn kind(&self, p: BlockPos) -> Kind {
        self.edits.get(&p).copied().unwrap_or_else(|| self.natural(p))
    }
}

/// How far the scripted dragon is in its cycle.
const CYCLE: i32 = 1500;
const FLY: i32 = 1000;
const LAND: i32 = 60;
const PERCH: i32 = 300;

pub struct Sim {
    pub grid: EndGrid,
    pub tick: i32,
    pub feet: Vec3,
    pub vel_y: f64,
    pub on_ground: bool,
    pub look: (f32, f32),
    pub health: f32,
    pub blocks: i32,
    pub arrows: i32,
    /// A bow is carried (the crystals fall to it only).
    pub bow: bool,
    pub drawn: i32,
    pub helmet: bool,
    pub crystals: Vec<Crystal>,
    pub dragon_hp: f64,
    pub enders: Vec<Vec3>,
    pub clouds: Vec<(Cloud, i32)>,
    pub arrows_in_flight: Vec<Projectile>,
    pub void_deaths: i32,
    pub angered: i32,
    pub swing_cooldown: i32,
    pub dragon_immune: i32,
    pub dragon_dead: bool,
    pub pending: Option<BlockPos>,
    pub exited: bool,
    pub deaths: i32,
    /// Beds in the pack, the one lying about, where the breath clouds spawn, bed strikes made.
    pub beds: i32,
    pub bed: Option<BlockPos>,
    pub cloud_at: Vec3,
    pub strikes: i32,
    pub armor: (f64, f64),
    /// Why each bridge leg stopped (the live run logs the same).
    pub bridge_log: Vec<String>,
}

impl Sim {
    pub fn new() -> Sim {
        let crystals = spikes_with(ORDER)
            .iter()
            .enumerate()
            .map(|(i, s)| Crystal { id: i as i32 + 1, pos: s.crystal_pos(), caged: s.caged })
            .collect();
        Sim {
            grid: EndGrid::new(),
            tick: 0,
            feet: Vec3::new(0.5, f64::from(GROUND), 30.5),
            vel_y: 0.0,
            on_ground: true,
            look: (0.0, 0.0),
            health: 20.0,
            blocks: 128,
            arrows: 64,
            bow: true,
            drawn: 0,
            helmet: false,
            crystals,
            dragon_hp: 200.0,
            enders: Vec::new(),
            clouds: Vec::new(),
            arrows_in_flight: Vec::new(),
            void_deaths: 0,
            angered: 0,
            swing_cooldown: 0,
            dragon_immune: 0,
            dragon_dead: false,
            pending: None,
            exited: false,
            deaths: 0,
            beds: 0,
            bed: None,
            cloud_at: Vec3::new(0.5, 64.0, 11.0),
            strikes: 0,
            armor: (0.0, 0.0),
            bridge_log: Vec::new(),
        }
    }

    /// The scripted dragon at this tick: (state, perched).
    pub fn dragon(&self) -> Option<DragonSeen> {
        if self.dragon_dead {
            return None;
        }
        let c = self.tick % CYCLE;
        let at = |t: i32| {
            let a = f64::from(t) * 0.02;
            Vec3::new(35.0 * a.cos(), 90.0, 35.0 * a.sin())
        };
        let (pos, vel) = if c < FLY {
            (at(c), Vec3::new(at(c + 1).x - at(c).x, 0.0, at(c + 1).z - at(c).z))
        } else if c < FLY + LAND {
            let f = f64::from(c - FLY) / f64::from(LAND);
            (Vec3::new(0.5, 90.0 - 24.0 * f, 0.5), Vec3::new(0.0, -0.4, 0.0))
        } else if c < FLY + LAND + PERCH {
            (Vec3::new(0.5, 66.0, 0.5), Vec3::new(0.0, 0.0, 0.0))
        } else {
            (Vec3::new(0.5, 70.0, 0.5), Vec3::new(0.0, 0.4, 0.0))
        };
        let head = if (FLY + LAND..FLY + LAND + PERCH).contains(&c) {
            Vec3::new(0.5, 66.0, 7.0)
        } else {
            let n = vel.x.hypot(vel.z).max(0.01);
            Vec3::new(pos.x + vel.x / n * 6.0, pos.y, pos.z + vel.z / n * 6.0)
        };
        Some(DragonSeen { pos, vel, head })
    }

    pub fn observe_with<R>(&self, f: impl FnOnce(&Obs) -> R) -> R {
        let clouds: Vec<Cloud> = self.clouds.iter().map(|c| c.0).collect();
        let o = Obs {
            grid: &self.grid,
            feet: self.feet,
            health: self.health,
            blocks: self.blocks,
            arrows: self.arrows,
            has_bow: self.bow,
            drawn: self.drawn,
            crystals: &self.crystals,
            dragon: self.dragon(),
            enders: &self.enders,
            clouds: &clouds,
            projectiles: &[],
            vel_y: self.vel_y,
            on_ground: self.on_ground,
            helmet: self.helmet,
            phase: None,
            portal: self.portal(),
            dragon_dead: self.dragon_dead,
        };
        f(&o)
    }
}

fn cell(p: Vec3) -> BlockPos {
    BlockPos::new(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
}

impl Sim {
    fn solid(&self, p: BlockPos) -> bool {
        self.grid.kind(p).is_solid()
    }

    fn face(&mut self, to: Vec3) {
        let e = Vec3::new(self.feet.x, self.feet.y + 1.62, self.feet.z);
        let (dx, dy, dz) = (to.x - e.x, to.y - e.y, to.z - e.z);
        self.look = ((-dx).atan2(dz).to_degrees() as f32, (-dy.atan2(dx.hypot(dz))).to_degrees() as f32);
    }

    /// Apply the bot's act for this tick.
    pub fn apply(&mut self, act: &EndAct) {
        if !matches!(act, EndAct::Shoot { .. }) {
            self.drawn = 0;
        }
        match act {
            EndAct::Walk { to } => {
                let (dx, dz) = (to.x - self.feet.x, to.z - self.feet.z);
                let d = dx.hypot(dz);
                self.look = ((-dx).atan2(dz).to_degrees() as f32, 0.0);
                if d > 0.05 {
                    let s = d.min(0.2) / d;
                    let free = |s: &Sim, n: Vec3| {
                        let c = cell(n);
                        !s.solid(c) && !s.solid(BlockPos::new(c.x, c.y + 1, c.z))
                    };
                    let n = Vec3::new(self.feet.x + dx * s, self.feet.y, self.feet.z + dz * s);
                    // slide along an obstacle when the straight step is blocked
                    for cand in [n, Vec3::new(n.x, n.y, self.feet.z), Vec3::new(self.feet.x, n.y, n.z)] {
                        if free(self, cand) {
                            self.feet = cand;
                            break;
                        }
                    }
                }
            }
            EndAct::Cross { goal } => self.bridge_run(*goal),
            EndAct::Rise { place } if self.on_ground && self.blocks > 0 => {
                self.vel_y = 0.42;
                self.on_ground = false;
                self.pending = Some(*place);
            }
            EndAct::Jump if self.on_ground => {
                self.vel_y = 0.42;
                self.on_ground = false;
            }
            EndAct::Break { at } => {
                let e = Vec3::new(self.feet.x, self.feet.y + 1.62, self.feet.z);
                if e.dist(at.center()) <= 4.6 && self.solid(*at) {
                    if self.grid.edits.get(at) == Some(&Kind::Solid) {
                        self.blocks += 1;
                    }
                    self.grid.edits.insert(*at, Kind::Air);
                }
            }
            EndAct::Place { at } if self.blocks > 0 => {
                self.grid.edits.insert(*at, Kind::Solid);
                self.blocks -= 1;
            }
            EndAct::Strike { aim, critical } => {
                self.face(*aim);
                let e = Vec3::new(self.feet.x, self.feet.y + 1.62, self.feet.z);
                if let Some(d) = self.dragon() {
                    if self.swing_cooldown == 0 && e.dist(d.head) <= 3.0 && self.dragon_immune == 0 {
                        self.dragon_hp -= if *critical { 10.5 } else { 7.0 };
                        self.dragon_immune = 10;
                    }
                }
                if self.swing_cooldown == 0 {
                    self.swing_cooldown = 12;
                }
            }
            EndAct::Shoot { yaw, pitch, release } => {
                self.look = (*yaw, *pitch);
                if *release && self.drawn >= 20 && self.arrows > 0 {
                    let e = Vec3::new(self.feet.x, self.feet.y + 1.62, self.feet.z);
                    let id = self.tick;
                    self.arrows_in_flight.push(Projectile { id, kind: crate::survival::combat::projectile::Kind::Arrow, pos: e, vel: launch_dir(*yaw, *pitch, crate::survival::combat::ranged::arrow_speed(20).unwrap_or(3.0)) });
                    self.arrows -= 1;
                    self.drawn = 0;
                } else {
                    self.drawn = (self.drawn + 1).min(20);
                }
            }
            EndAct::PlaceBed { at } if self.beds > 0 && self.bed.is_none() => {
                let e = Vec3::new(self.feet.x, self.feet.y + 1.62, self.feet.z);
                if e.dist(at.center()) <= 4.5 && !self.solid(*at) {
                    self.beds -= 1;
                    self.bed = Some(*at);
                }
            }
            EndAct::UseBed { at } if self.bed == Some(*at) => {
                // the click needs the eye to see the top of the bed
                let top = Vec3::new(f64::from(at.x) + 0.5, f64::from(at.y) + 0.5625, f64::from(at.z) + 0.5);
                let e = Vec3::new(self.feet.x, self.feet.y + 1.62, self.feet.z);
                if e.dist(top) <= 4.5 && super::bedstrike::cover_on(&self.grid, e, top) == 0 {
                    self.bed_blast(*at);
                }
            }
            EndAct::Hold { face } => self.face(*face),
            _ => {}
        }
    }
}

impl Sim {
    fn physics(&mut self) {
        if let Some(p) = self.pending {
            if self.feet.y >= f64::from(p.y) + 1.0 {
                self.grid.edits.insert(p, Kind::Solid);
                self.blocks -= 1;
                self.pending = None;
            } else if self.on_ground && self.vel_y <= 0.0 {
                self.pending = None;
            }
        }
        let below = |s: &Sim, y: f64| s.solid(cell(Vec3::new(s.feet.x, y, s.feet.z)));
        if self.on_ground && !below(self, self.feet.y - 0.01) {
            self.on_ground = false;
        }
        if !self.on_ground {
            self.feet.y += self.vel_y;
            self.vel_y = (self.vel_y - 0.08) * 0.98;
            if self.vel_y < 0.0 && below(self, self.feet.y) {
                self.feet.y = self.feet.y.floor() + 1.0;
                self.vel_y = 0.0;
                self.on_ground = true;
            }
        }
    }

    /// A bed clicked in the End: power 5. The dragon's head within 5 takes 45; the bot takes 12
    /// unless a block stands on the line from the blast to its feet and its middle.
    fn bed_blast(&mut self, at: BlockPos) {
        let c = at.center();
        self.bed = None;
        self.strikes += 1;
        if self.dragon().is_some_and(|d| d.head.dist(c) <= 5.0) {
            self.dragon_hp -= 45.0;
        }
        self.health -= super::bedstrike::blast_damage(&self.grid, c, self.feet, self.armor) as f32;
    }

    fn explode(&mut self, at: Vec3) {
        let d = self.feet.dist(at);
        if d < 12.0 {
            let imp = 1.0 - d / 12.0;
            self.health -= ((imp * imp + imp) / 2.0 * 84.0 + 1.0) as f32;
        }
    }

    fn arrows_step(&mut self) {
        let mut keep = Vec::new();
        let flying = std::mem::take(&mut self.arrows_in_flight);
        'arrow: for mut a in flying {
            let (v0, p0) = (a.vel, a.pos);
            // in quarter-tick sub steps so a fast arrow cannot skip over a hit box
            for i in 1..=12 {
                let f = f64::from(i) / 12.0;
                let p = Vec3::new(p0.x + v0.x * f, p0.y + v0.y * f, p0.z + v0.z * f);
                if self.solid(cell(p)) || p.y < -10.0 {
                    continue 'arrow;
                }
                if let Some(i) = self.crystals.iter().position(|c| c.centre().dist(p) < 1.3) {
                    let c = self.crystals.remove(i);
                    self.explode(c.centre());
                    continue 'arrow;
                }
                if let Some(d) = self.dragon() {
                    if d.head.dist(p) < 2.5 && self.dragon_immune == 0 {
                        self.dragon_hp -= 9.0;
                        self.dragon_immune = 10;
                        continue 'arrow;
                    }
                }
            }
            a.pos = Vec3::new(p0.x + v0.x, p0.y + v0.y, p0.z + v0.z);
            a.vel = Vec3::new(v0.x * DRAG, v0.y * DRAG - GRAVITY, v0.z * DRAG);
            keep.push(a);
        }
        self.arrows_in_flight = keep;
    }

    /// Advance the world one tick after the bot's act.
    pub fn advance(&mut self) {
        self.tick += 1;
        self.swing_cooldown = (self.swing_cooldown - 1).max(0);
        self.dragon_immune = (self.dragon_immune - 1).max(0);
        self.physics();
        // natural regeneration with a full food bar: half a heart per 40 ticks (1 HP per 80)
        if self.tick % 80 == 0 && self.health > 0.0 {
            self.health = (self.health + 1.0).min(20.0);
        }
        self.arrows_step();
        if !self.crystals.is_empty() && self.tick % 10 == 0 {
            self.dragon_hp = (self.dragon_hp + 1.0).min(200.0);
        }
        let c = self.tick % CYCLE;
        if self.crystals.is_empty() && (FLY + LAND..FLY + LAND + PERCH).contains(&c) && self.tick % 100 == 0 {
            self.clouds.push((Cloud { pos: self.cloud_at, radius: 3.0 }, 600));
        }
        for cl in &mut self.clouds {
            cl.1 -= 1;
        }
        self.clouds.retain(|c| c.1 > 0);
        if self.clouds.iter().any(|(c, _)| (self.feet.y - c.pos.y).abs() < 2.0 && self.feet.horiz_dist(c.pos) < c.radius) {
            self.health -= 0.3;
        }
        if endermen::any_stare(&self.grid, self.feet, self.look.0, self.look.1, &self.enders, self.helmet) {
            self.angered += 1;
        }
        if self.feet.y < 0.0 {
            self.void_deaths += 1;
            self.respawn();
        } else if self.health <= 0.0 {
            self.respawn();
        }
        if let Some(p) = self.portal() {
            self.exited |= self.feet.horiz_dist(p) < 0.4 && self.feet.y < p.y + 0.5;
        }
        if self.dragon_hp <= 0.0 {
            self.dragon_dead = true;
        }
    }

    /// Stand on the arrival platform again (re-entry after a death) with full health.
    pub fn arrive(&mut self) {
        self.health = 20.0;
        self.feet = Vec3::new(0.5, f64::from(GROUND), 30.5);
        self.vel_y = 0.0;
        self.on_ground = true;
        self.pending = None;
    }

    fn respawn(&mut self) {
        self.deaths += 1;
        self.health = 20.0;
        self.feet = Vec3::new(0.5, f64::from(GROUND), 30.5);
        self.vel_y = 0.0;
        self.on_ground = true;
        self.pending = None;
    }
}

impl super::driver::EndBody for Sim {
    fn grid(&self) -> Box<dyn Grid + '_> {
        Box::new(&self.grid)
    }
    fn snap(&self) -> super::driver::Snap {
        super::driver::Snap {
            feet: self.feet,
            health: self.health,
            blocks: self.blocks,
            arrows: self.arrows,
            has_bow: self.bow,
            drawn: self.drawn,
            crystals: self.crystals.clone(),
            dragon: self.dragon(),
            enders: self.enders.clone(),
            clouds: self.clouds.iter().map(|c| c.0).collect(),
            projectiles: Vec::new(),
            vel_y: self.vel_y,
            on_ground: self.on_ground,
            helmet: self.helmet,
            phase: None,
            portal: self.portal(),
            exited: self.exited,
            charged: self.swing_cooldown == 0,
            dragon_dead: self.dragon_dead,
            beds: self.beds,
            armor: self.armor,
        }
    }
    fn act(&mut self, a: &EndAct) -> Result<(), crate::survival::run::Fail> {
        self.apply(a);
        Ok(())
    }
    fn tick(&mut self) -> Result<(), crate::survival::run::Fail> {
        self.advance();
        Ok(())
    }
}

impl Sim {
    /// A sim with no natural island, pillars or crystals (a scenario places its own blocks).
    pub fn blank() -> Sim {
        let mut s = Sim::new();
        s.grid = EndGrid::blank();
        s.crystals.clear();
        s
    }
}

impl Default for Sim {
    fn default() -> Self {
        Sim::new()
    }
}

impl Default for EndGrid {
    fn default() -> Self {
        EndGrid::new()
    }
}

impl Sim {
    /// The exit portal opens where the dragon died.
    pub fn portal(&self) -> Option<Vec3> {
        self.dragon_dead.then(|| Vec3::new(3.5, f64::from(GROUND), 0.5))
    }

    /// The bridge as live `cross_gap` runs it: the planned legs with the real `Bridge` planner,
    /// one client tick per step and the server's placement checks, until the far side or a stop.
    /// Every stop is recorded with its reason in `bridge_log`.
    pub fn bridge_run(&mut self, goal: Vec3) {
        let c = match super::super::moves::gap::plan(&self.grid, self.feet, goal, false, false, self.blocks) {
            Ok(c) => c,
            Err(why) => {
                self.bridge_log.push(format!("plan refused: {why}"));
                return;
            }
        };
        let mut rig = Rig::at(self.feet);
        rig.body.on_ground = self.on_ground;
        rig.body.vel.y = self.vel_y;
        for (n, up) in c.legs() {
            let opts = if up { Opts { mode: Mode::Speed, ..c.opts } } else { c.opts };
            let mut b = match Bridge::new(opts, c.dir, up, n, self.blocks) {
                Ok(b) => b,
                Err(e) => {
                    self.bridge_log.push(format!("leg refused: {e}"));
                    break;
                }
            };
            let max = 20 * (n as u32 + 10) * 4;
            let mut ticks = 0;
            while b.stop() == Stop::Running && ticks < max && rig.body.feet.y >= 0.0 {
                let act = b.step(&rig, &self.grid, self.blocks, false);
                self.bridge_tick(&mut rig, &act);
                ticks += 1;
            }
            self.bridge_log.push(format!("leg n={n} up={up} stop={:?} ticks={ticks} blocks={}", b.stop(), self.blocks));
            if b.stop() != Stop::Done {
                break;
            }
        }
        self.feet = rig.body.feet;
        self.on_ground = rig.body.on_ground;
        self.vel_y = rig.body.vel.y;
    }

    fn bridge_tick(&mut self, rig: &mut Rig, a: &Act) {
        rig.sneak = a.sneak;
        if a.first {
            self.bridge_place(rig, a);
        }
        let walk = if a.block { (a.walk.0 * 0.2, a.walk.1 * 0.2) } else { a.walk };
        rig.step(&self.grid, walk, a.jump);
        if !a.first {
            self.bridge_place(rig, a);
        }
    }

    fn bridge_place(&mut self, rig: &Rig, a: &Act) {
        if let Some((sup, face)) = a.place {
            let target = sup.offset(face);
            let ok = self.blocks > 0 && click_point(&self.grid, rig.eye(), rig.body.feet, sup, face).is_some() && !self.grid.kind(target).is_solid();
            if ok {
                self.grid.edits.insert(target, Kind::Build);
                self.blocks -= 1;
            }
        }
    }
}
