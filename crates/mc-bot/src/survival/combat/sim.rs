//! A small synthetic server for the pure fight logic: the real [`decide`] and [`Body`] against
//! simplified mobs (docs/RE/combat.md). A simulation finds logic errors; it is no live proof.

use super::body::{Body, BLOCKING_STEP};
use super::deadend::is_dead_end;
use super::field::standable;
use super::gear::sweep_safe;
use super::grid::{Grid, Kind, TestGrid};
use super::mobs::Hostile;
use super::sight::{eye, eye_distance, hit_point, ray_entry, REACH};
use super::sim_mobs::{act, Actor};
use super::sim_world::{Exposure, Rng};
use super::tactics::{decide, ENGAGE};
use super::threat::Strength;
use super::view::{Decision, Memory, View, Why};
use super::wallin::shell;
use crate::motion::{SPRINT_STEP, WALK_STEP};
use crate::nav::{cell_feet, feet_cell};
use crate::world::{look_at, BlockPos, Vec3};

/// Block lookups one decision may make; a search that runs away fails here instead of hanging.
const LOOKUPS: u64 = 5_000_000;

struct Counted<'a>(&'a TestGrid, std::cell::Cell<u64>, &'a Cache);

/// A flat copy of the blocks around the start, filled as they are asked for: the sweeps run
/// thousands of fights. Cleared when the world changes.
struct Cache(Vec<std::cell::Cell<Option<Kind>>>);

const WIDE: i32 = 80;
const TALL: i32 = 32;

impl Cache {
    fn new() -> Cache {
        Cache(vec![Default::default(); (WIDE * WIDE * TALL) as usize])
    }
    fn clear(&self) {
        self.0.iter().for_each(|c| c.set(None));
    }
    fn kind(&self, grid: &TestGrid, p: BlockPos) -> Kind {
        let (x, y, z) = (p.x + WIDE / 2, p.y - grid.floor + TALL / 2, p.z + WIDE / 2);
        if !((0..WIDE).contains(&x) && (0..TALL).contains(&y) && (0..WIDE).contains(&z)) {
            return grid.kind(p);
        }
        let slot = &self.0[((y * WIDE + z) * WIDE + x) as usize];
        slot.get().unwrap_or_else(|| {
            let k = grid.kind(p);
            slot.set(Some(k));
            k
        })
    }
}

impl Grid for Counted<'_> {
    fn kind(&self, p: BlockPos) -> Kind {
        self.1.set(self.1.get() + 1);
        assert!(self.1.get() <= LOOKUPS, "one decision made more than {LOOKUPS} block lookups");
        self.2.kind(self.0, p)
    }
}

fn actors(floor: f64, first: i32, mobs: &[(i32, f64, f64)]) -> Vec<Actor> {
    let make = |(i, m): (usize, &(i32, f64, f64))| Actor::new(Hostile::new(first + i as i32, m.0, Vec3::new(m.1, floor, m.2)).unwrap());
    mobs.iter().enumerate().map(make).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Won,
    Died,
    Walled,
    /// Alive with mobs left when the ticks ran out.
    TimeUp,
}

#[derive(Debug)]
// some fields are only read through the printed report
#[allow(dead_code)]
pub struct Outcome {
    pub end: End,
    pub health: f64,
    pub kills: usize,
    pub swings: u32,
    pub ticks: u32,
    pub blasts: u32,
    pub dead_end_entries: u32,
    /// Closest the survivors were to the bot at the end.
    pub nearest: f64,
    pub worst_lookups: u64,
    pub feet: Vec3,
    /// Mobs alive or still to come at the end.
    pub left: usize,
    pub world: Exposure,
    /// Ticks on which the bot stood near a player with a mob on its heels there.
    pub led_to_player: u32,
}

pub struct Sim {
    pub grid: TestGrid,
    pub body: Body,
    pub yaw: f32,
    pub health: f64,
    pub me: Strength,
    pub shield_ticks: u32,
    pub mobs: Vec<Actor>,
    pub blasts: u32,
    /// Hard difficulty: harder hits and twice the bow rate.
    pub hard: bool,
    pub rng: Rng,
    pub world: Exposure,
    /// Friendly players, standing still.
    pub players: Vec<Vec3>,
    /// Mobs that arrive later: (tick, mobs), earliest first.
    pub waves: Vec<(u32, Vec<Actor>)>,
    /// Ticks of protection left after a hit, and that hit's strength.
    pub immune: u32,
    pub last_hit: f64,
    /// Shell blocks still to be placed while walling in, one every few ticks.
    walling: Vec<crate::world::BlockPos>,
}

/// Ticks one placed block takes (the live bot waits for the server).
const PLACE_TICKS: u32 = 4;
/// A bot this near a player with a mob this near the player has brought the fight to them.
const NEAR_PLAYER: f64 = 6.0;

impl Sim {
    pub fn new(grid: TestGrid, me: Strength, feet: (f64, f64), mobs: &[(i32, f64, f64)]) -> Sim {
        let floor = f64::from(grid.floor);
        let mobs = actors(floor, 1, mobs);
        let body = Body::at(Vec3::new(feet.0, floor, feet.1));
        Sim { grid, body, yaw: 0.0, health: f64::from(me.health), me, shield_ticks: 0, mobs, blasts: 0, hard: false, rng: Rng::new(1), world: Exposure::default(), players: Vec::new(), waves: Vec::new(), walling: Vec::new(), immune: 0, last_hit: 0.0 }
    }

    pub fn wave(&mut self, tick: u32, mobs: &[(i32, f64, f64)]) {
        let first = 100 * (self.waves.len() as i32 + 1);
        self.waves.push((tick, actors(f64::from(self.grid.floor), first, mobs)));
    }

    pub fn run(mut self, limit: u32) -> Outcome {
        let mut memory = Memory::default();
        let (mut since_swing, mut swings, mut kills) = (100, 0, 0);
        let (mut entries, mut inside, mut worst) = (0, false, 0);
        let (mut eating, mut walled) = (0u32, false);
        let (mut tick, mut quiet) = (0, true);
        let (mut axe, mut missed, mut led) = (false, 0u32, 0);
        let cache = Cache::new();
        while tick < limit && self.health > 0.0 && !(self.mobs.is_empty() && self.waves.is_empty()) && !walled {
            tick += 1;
            while self.waves.first().is_some_and(|w| w.0 <= tick) {
                let arrived = self.waves.remove(0).1;
                self.mobs.extend(arrived);
            }
            let seen: Vec<Hostile> = self.mobs.iter().map(|a| a.mob.clone()).collect();
            let me = Strength { health: self.health as f32, ..self.me };
            let counted = Counted(&self.grid, Default::default(), &cache);
            let view = View { grid: &counted, feet: self.body.feet, mobs: &seen, bystanders: &self.players, players: &self.players, me, since_swing, charge: if axe { 25 } else { 13 }, sweeping: !axe, spare: !axe, has_food: false, blocks: 32 };
            let mut decision = decide(&view, &mut memory);
            worst = worst.max(counted.1.get());
            if eating > 0 {
                eating -= 1;
                decision = Decision::Eat;
            }
            quiet = decision == Decision::Done;
            // placing the shell keeps the hands busy, as the blocking live call does
            let busy = !self.walling.is_empty();
            if busy {
                decision = Decision::Eat;
            }
            let mut path = Vec::new();
            let mut stride = 0.0;
            let mut blocking = false;
            match decision {
                Decision::Strike { id, aim, sprint } => {
                    assert!(since_swing >= if axe { 25 } else { 13 }, "swung before the charge was full");
                    let i = self.mobs.iter().position(|a| a.mob.id() == id).expect("struck something that is not a tracked mob");
                    let mob = self.mobs[i].mob.clone();
                    assert!(hit_point(&self.grid, self.body.feet, &mob).is_some(), "no sight or reach: {mob:?}");
                    assert!(eye_distance(self.body.feet, &mob) <= REACH && ray_entry(eye(self.body.feet), aim, &mob) <= REACH);
                    // a shield that is up has to come down first
                    if !axe && !sweep_safe(mob.pos, &self.players) {
                        // the live hands answer by taking the axe, which restarts the charge
                        (axe, since_swing) = (true, 0);
                    } else if self.shield_ticks == 0 {
                        self.face(aim);
                        (since_swing, swings) = (0, swings + 1);
                        let damage = if axe { 9.0 } else { f64::from(self.me.weapon_damage) };
                        if self.mobs[i].hurt(&self.grid, self.body.feet, sprint, damage) {
                            self.mobs.remove(i);
                            kills += 1;
                        }
                    }
                }
                Decision::Block { face, path: p } => {
                    self.face(face);
                    (path, stride, blocking) = (p, BLOCKING_STEP, self.me.shield);
                }
                Decision::Move { path: p, face, sprint, why } => {
                    for c in p.iter().skip(1).filter(|_| why != Why::GetOut) {
                        assert!(standable(&self.grid, *c), "a route through {c:?}, where nobody can stand");
                    }
                    // knockback may put the bot in a pocket, but it never chooses to go into one
                    if let Some(end) = p.last().filter(|_| p.len() > 1 && why != Why::GetOut) {
                        assert!(!is_dead_end(&self.grid, *end), "chose a route into a dead end at {end:?}");
                    }
                    let aim = face.or_else(|| p.last().map(|c| cell_feet(*c)));
                    stride = if sprint && face.is_none() { SPRINT_STEP } else { WALK_STEP };
                    if let Some(a) = aim {
                        self.face(a);
                    }
                    path = p;
                }
                Decision::Hold { face } => self.face(face),
                Decision::WallIn => {
                    let here = feet_cell(self.body.feet);
                    let centre = cell_feet(here);
                    (self.body.feet.x, self.body.feet.z) = (centre.x, centre.z);
                    self.walling = shell(here).into_iter().filter(|at| !self.grid.kind(*at).is_solid()).rev().collect();
                    missed = 0;
                }
                Decision::Eat | Decision::Done => {}
            }
            if tick % PLACE_TICKS == 0 {
                if let Some(at) = self.walling.pop() {
                    // the server refuses a block where a mob stands
                    if self.mobs.iter().any(|a| a.occupies(at)) {
                        missed += 1;
                    } else {
                        self.grid.set.insert(at, Kind::Build);
                        cache.clear();
                    }
                    walled = self.walling.is_empty() && missed == 0;
                }
            }
            self.shield_ticks = if blocking { self.shield_ticks + 1 } else { 0 };
            // lava drags
            if self.world.in_lava {
                stride *= 0.5;
            }
            let (walk, jump) = self.body.follow(&mut path, stride);
            assert!(walk.0.hypot(walk.1) <= SPRINT_STEP + 1e-9, "faster than a sprint");
            self.body.step(&self.grid, walk, jump);
            let fed = self.me.food >= 18;
            self.world.tick(&self.grid, self.body.feet, self.body.on_ground, &mut self.health, fed);
            assert!(self.body.feet.y < f64::from(self.grid.floor) + 2.5, "flying: {:?}", self.body.feet);
            since_swing += 1;
            act(&mut self);
            let feet = self.body.feet;
            led += u32::from(self.players.iter().any(|p| {
                feet.horiz_dist(*p) < NEAR_PLAYER && self.mobs.iter().any(|a| a.mob.pos.horiz_dist(*p) < 4.0 && a.mob.pos.dist(feet) < 8.0)
            }));
            if tick % 5 == 0 && !walled {
                let now = is_dead_end(&self.grid, feet_cell(self.body.feet));
                if now && !inside && self.mobs.iter().any(|a| a.mob.pos.dist(self.body.feet) < ENGAGE) {
                    entries += 1;
                }
                inside = now;
            }
        }
        let nearest = self.mobs.iter().map(|a| a.mob.pos.dist(self.body.feet)).fold(f64::MAX, f64::min);
        let end = if self.health <= 0.0 {
            End::Died
        } else if walled {
            End::Walled
        } else if (self.mobs.is_empty() && self.waves.is_empty()) || (quiet && nearest >= ENGAGE) {
            End::Won
        } else {
            End::TimeUp
        };
        Outcome { end, health: self.health.max(0.0), kills, swings, ticks: tick, blasts: self.blasts, dead_end_entries: entries, nearest, worst_lookups: worst, feet: self.body.feet, left: self.mobs.len() + self.waves.iter().map(|w| w.1.len()).sum::<usize>(), world: self.world, led_to_player: led }
    }

    fn face(&mut self, point: Vec3) {
        self.yaw = look_at(eye(self.body.feet), point).0;
    }
}
