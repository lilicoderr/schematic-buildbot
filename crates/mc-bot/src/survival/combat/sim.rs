//! A small synthetic server for the pure fight logic: the real [`decide`] and [`Body`] against
//! simplified mobs (docs/RE/combat.md). A simulation finds logic errors; it is no live proof.

use super::body::{Body, BLOCKING_STEP};
use super::deadend::is_dead_end;
use super::field::standable;
use super::grid::{Grid, Kind, TestGrid};
use super::mobs::{Hostile, MobKind, BOW_RANGE};
use super::sight::{eye, eye_distance, hit_point, mob_sees, ray_entry, REACH};
use super::sim_mobs::{act, Actor};
use super::tactics::{decide, ENGAGE};
use super::threat::Strength;
use super::view::{Decision, Memory, View};
use super::supply::{adjust, Dur, Wear};
use super::wallin::shell;
use crate::motion::{SPRINT_STEP, WALK_STEP};
use crate::nav::{cell_feet, feet_cell};
use crate::world::{look_at, BlockPos, Vec3};

/// Block lookups one decision may make; a search that runs away fails here instead of hanging.
const LOOKUPS: u64 = 5_000_000;

struct Counted<'a>(&'a TestGrid, std::cell::Cell<u64>);

impl Grid for Counted<'_> {
    fn kind(&self, p: BlockPos) -> Kind {
        self.1.set(self.1.get() + 1);
        assert!(self.1.get() <= LOOKUPS, "one decision made more than {LOOKUPS} block lookups");
        self.0.kind(p)
    }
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
    /// Meals started, ticks of eating spent in an archer's sight within bow range or with a
    /// melee mob close, and blocks placed.
    pub ate: u32,
    pub exposed_ticks: u32,
    pub placed: u32,
    /// Meals let go of before they were finished.
    pub aborted: u32,
    /// Health lost to every hit, and how many of the hits were arrows.
    pub taken: f64,
    pub arrow_hits: u32,
    /// Swings made in a tick in which the bot also walked.
    pub moving_swings: u32,
    /// Bow-draw ticks of the nearest drawing skeleton when the shield first went up for it.
    pub block_at_draw: Option<i32>,
    /// Ticks the shield was up.
    pub shield_total: u32,
    /// Arrows loosed.
    pub loosed: u32,
    /// Ticks the shield was up with no arrow flying and no archer drawing.
    pub idle_shield: u32,
    pub wear: Box<Wear>,
}

pub struct Sim {
    pub grid: TestGrid,
    pub body: Body,
    pub yaw: f32,
    pub health: f64,
    pub me: Strength,
    pub shield_ticks: u32,
    pub mobs: Vec<Actor>,
    /// Arrows in flight with the ticks they have flown, and the last id given out.
    pub flying: Vec<(super::projectile::Projectile, u32)>,
    pub next_arrow: i32,
    /// The decision of this tick and the tick number, for the report of a hit.
    pub last: (u32, String),
    pub blasts: u32,
    /// The bot carries food (a meal heals 6 and feeds 6).
    pub food: bool,
    /// Blocks the bot may place (cobblestone in the hotbar).
    pub blocks: i32,
    pub trace: bool,
    pub taken: f64,
    pub arrow_hits: u32,
    pub moving_swings: u32,
    pub block_at_draw: Option<i32>,
    /// Ticks the shield was up.
    pub shield_total: u32,
    pub idle_shield: u32,
    pub has_bow: bool,
    pub arrows: i32,
    /// Gear wear: used up by swings, blocked and taken hits (supply.rs).
    pub wear: Wear,
}

impl Sim {
    pub fn new(grid: TestGrid, me: Strength, feet: (f64, f64), mobs: &[(i32, f64, f64)]) -> Sim {
        let floor = f64::from(grid.floor);
        let mobs = mobs
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let mut a = Actor::new(Hostile::new(i as i32 + 1, m.0, Vec3::new(m.1, floor, m.2)).unwrap());
                // live archers do not start in step: each notices the bot at its own moment
                a.stagger(i as i32);
                a
            })
            .collect();
        let body = Body::at(Vec3::new(feet.0, floor, feet.1));
        Sim { grid, body, yaw: 0.0, health: f64::from(me.health), me, shield_ticks: 0, mobs, flying: Vec::new(), next_arrow: 1000, last: (0, String::new()), blasts: 0, food: false, blocks: 32, taken: 0.0, arrow_hits: 0, moving_swings: 0, block_at_draw: None, has_bow: false, arrows: 0, trace: false, shield_total: 0, idle_shield: 0, wear: Wear::default() }
    }

    /// The archers stand where they are, as live skeletons do at their distance.
    pub fn with_standing_archers(mut self) -> Sim {
        for a in &mut self.mobs {
            a.holds = true;
        }
        self
    }

    /// Archers that cannot be killed: the exchange of arrows goes on for the whole run.
    pub fn with_immortal_archers(mut self) -> Sim {
        for a in &mut self.mobs {
            a.immortal = true;
        }
        self
    }

    /// Give the bot a bow and arrows.
    pub fn with_bow(mut self, arrows: i32) -> Sim {
        (self.has_bow, self.arrows) = (true, arrows);
        self
    }

    /// Give the bot a lava bucket.
    pub fn with_lava(mut self) -> Sim {
        self.wear.lava_bucket = true;
        self
    }

    /// Give the bot worn gear (and the food items it carries).
    pub fn with_wear(mut self, wear: Wear) -> Sim {
        self.wear = wear;
        self
    }

    /// A swing wears the weapon by one; on its last uses a spare takes over (kit's choice).
    fn wear_weapon(&mut self) {
        let Some(w) = self.wear.weapon.as_mut() else { return };
        w.left -= 1;
        if w.left <= super::supply::SWAP_AT && self.wear.spare_weapon {
            self.wear = Wear { weapon: Some(Dur { left: w.max, max: w.max }), spare_weapon: false, ..self.wear };
            self.me.weapon_damage -= 1.0;
        } else if w.left <= 0 {
            self.wear.weapon = None;
            self.me.weapon_damage = 1.0;
        }
    }

    /// The bot has food and the given strength.
    pub fn with_food(mut self) -> Sim {
        self.food = true;
        self
    }

    /// Exposure while eating: seen by an archer inside bow range, or a melee mob within reach
    /// of a swing.
    fn exposed(&self) -> bool {
        self.mobs.iter().any(|a| {
            let (m, d) = (&a.mob, a.mob.pos.dist(self.body.feet));
            match m.kind() {
                MobKind::Skeleton => d < BOW_RANGE && mob_sees(&self.grid, m, self.body.feet),
                _ => d < 3.0,
            }
        })
    }

    /// A vanilla-legal placement: free cell, supported, within reach, not in a body, 4 ticks
    /// after the last one.
    fn place(&mut self, at: BlockPos, tick: u32, last: &mut u32) {
        assert!(self.grid.kind(at) == Kind::Air, "placed into {at:?}, which is not air");
        assert!(self.blocks > 0, "placed with no block");
        assert!(tick - *last >= 4 || *last == 0, "placed twice within 4 ticks");
        let centre = Vec3::new(f64::from(at.x) + 0.5, f64::from(at.y) + 0.5, f64::from(at.z) + 0.5);
        assert!(eye(self.body.feet).dist(centre) <= 4.5, "placement out of reach: {at:?} from {:?} at tick {tick}", self.body.feet);
        let f = self.body.feet;
        let in_body = f.x + 0.3 > f64::from(at.x) && f.x - 0.3 < f64::from(at.x + 1) && f.z + 0.3 > f64::from(at.z) && f.z - 0.3 < f64::from(at.z + 1) && f.y + 1.8 > f64::from(at.y) && f.y < f64::from(at.y + 1);
        assert!(!in_body, "placed into the bot's own body at {at:?}");
        for a in &self.mobs {
            assert!(a.mob.pos.horiz_dist(centre) > 0.9 || (a.mob.pos.y - centre.y).abs() > 2.0, "placed onto a mob at {at:?}");
        }
        let (x, y, z) = (at.x, at.y, at.z);
        let near = [(x + 1, y, z), (x - 1, y, z), (x, y + 1, z), (x, y - 1, z), (x, y, z + 1), (x, y, z - 1)];
        assert!(near.iter().any(|p| self.grid.kind(BlockPos::new(p.0, p.1, p.2)).is_solid()), "nothing to place {at:?} against");
        self.grid.set.insert(at, Kind::Build);
        self.blocks -= 1;
        *last = tick;
    }

    pub fn run(mut self, limit: u32) -> Outcome {
        let mut memory = Memory::default();
        let (mut since_swing, mut swings, mut kills) = (100, 0, 0);
        let (mut entries, mut inside, mut worst) = (0, false, 0);
        let (mut ticks_eating, mut aborted, mut walled, mut busy) = (0u32, 0u32, false, 0u32);
        let (mut tick, mut quiet) = (0u32, true);
        let (mut ate, mut exposed_ticks, mut placed, mut last_place) = (0u32, 0u32, 0u32, 0u32);
        let (mut drawn, mut in_hand, mut loosed) = (0, false, 0u32);
        let mut previous: std::collections::HashMap<i32, Vec3> = Default::default();
        while tick < limit && self.health > 0.0 && !self.mobs.is_empty() {
            tick += 1;
            for a in &mut self.mobs {
                if let Some(p) = previous.get(&a.mob.id()) {
                    a.mob.vel = Vec3::new(a.mob.pos.x - p.x, a.mob.pos.y - p.y, a.mob.pos.z - p.z);
                }
                previous.insert(a.mob.id(), a.mob.pos);
            }
            let bow_view = super::view::Bow { have: self.has_bow, arrows: self.arrows, drawn, in_hand };
            let flying: Vec<super::projectile::Projectile> = self.flying.iter().map(|a| a.0).collect();
            let seen: Vec<Hostile> = self.mobs.iter().map(|a| a.mob.clone()).collect();
            let me = adjust(Strength { health: self.health as f32, ..self.me }, &self.wear);
            let counted = Counted(&self.grid, Default::default());
            let view = View { grid: &counted, feet: self.body.feet, mobs: &seen, bystanders: &[], projectiles: &flying, me, since_swing, charge: 13, sweeping: true, has_food: self.food, blocks: self.blocks, bow: bow_view, wear: self.wear, eating: ticks_eating as i32 };
            let f = self.body.feet;
            let decision = if busy > 0 {
                busy -= 1;
                Decision::Hold { face: Vec3::new(f.x + 1.0, f.y + 1.6, f.z) }
            } else {
                decide(&view, &mut memory)
            };
            worst = worst.max(counted.1.get());
            // a meal goes on only while the bot keeps eating; anything else lets go: nothing eaten
            if ticks_eating > 0 && decision != Decision::Eat {
                (ticks_eating, aborted) = (0, aborted + 1);
            }
            if self.trace && tick % 10 == 0 {
                let near: Vec<String> = self.mobs.iter().map(|a| format!("({:.1},{:.1})", a.mob.pos.x, a.mob.pos.z)).collect();
                let short: String = format!("{decision:?}").chars().take(60).collect();
                println!("TRACE t{tick} {} hp{:.0} ({:.1},{:.1}) {} {short}", memory.phase, self.health, self.body.feet.x, self.body.feet.z, near.join(""));
            }
            self.last = (tick, format!("{decision:?}").chars().take(90).collect());
            quiet = decision == Decision::Done;
            if !matches!(decision, Decision::Shoot { .. }) {
                if in_hand {
                    since_swing = 0;
                }
                (drawn, in_hand) = (0, false);
            }
            let mut path = Vec::new();
            let mut stride = 0.0;
            let mut blocking = false;
            let mut rising = false;
            let mut direct: Option<((f64, f64), bool)> = None;
            match decision {
                Decision::Strike { id, aim, sprint, path: p } => {
                    assert!(since_swing >= 13, "swung before the charge was full");
                    let i = self.mobs.iter().position(|a| a.mob.id() == id).expect("struck something that is not a tracked mob");
                    let mob = self.mobs[i].mob.clone();
                    assert!(hit_point(&self.grid, self.body.feet, &mob).is_some(), "no sight or reach: {mob:?}");
                    assert!(eye_distance(self.body.feet, &mob) <= REACH && ray_entry(eye(self.body.feet), aim, &mob) <= REACH);
                    // the shield comes down and the swing lands in the same tick
                    self.face(aim);
                    (since_swing, swings) = (0, swings + 1);
                    self.wear_weapon();
                    if p.len() > 1 {
                        self.moving_swings += 1;
                        (path, stride) = (p, WALK_STEP);
                    }
                    if self.mobs[i].hurt(&self.grid, self.body.feet, sprint) {
                        self.mobs.remove(i);
                        kills += 1;
                    }
                }
                Decision::Block { face, path: p } => {
                    self.face(face);
                    (path, stride, blocking) = (p, BLOCKING_STEP, self.me.shield);
                    if self.shield_ticks == 0 && self.block_at_draw.is_none() {
                        self.block_at_draw = self.mobs.iter().filter(|a| a.mob.drawing).map(|a| a.mob.draw_ticks).min();
                    }
                }
                Decision::Move { path: p, face, sprint, .. } => {
                    for c in p.iter().skip(1) {
                        assert!(standable(&self.grid, *c), "a route through {c:?}, where nobody can stand");
                    }
                    // knockback may put the bot in a pocket, but it never chooses to go into one
                    if let Some(end) = p.last().filter(|_| p.len() > 1) {
                        assert!(!is_dead_end(&self.grid, *end), "chose a route into a dead end at {end:?}");
                    }
                    let aim = face.or_else(|| p.last().map(|c| cell_feet(*c)));
                    stride = if sprint && face.is_none() { SPRINT_STEP } else { WALK_STEP };
                    if let Some(a) = aim {
                        self.face(a);
                    }
                    path = p;
                }
                Decision::Shoot { yaw, pitch, release } => {
                    self.yaw = yaw;
                    in_hand = true;
                    drawn += 1;
                    if release {
                        assert!(drawn >= super::ranged::FULL_DRAW, "loosed a weak arrow");
                        assert!(self.arrows > 0, "no arrows left");
                        (drawn, self.arrows, loosed) = (0, self.arrows - 1, loosed + 1);
                        if let Some(b) = self.wear.bow.as_mut() {
                            b.left -= 1;
                        }
                        if let Some(i) = super::sim_bow::loose(&self, yaw, pitch) {
                            if self.mobs[i].shot(6.0) {
                                self.mobs.remove(i);
                                kills += 1;
                            }
                        }
                    }
                }
                Decision::Rise { place } => {
                    rising = true;
                    if let Some(at) = place {
                        self.place(at, tick, &mut last_place);
                        placed += 1;
                        busy = 3;
                    }
                }
                Decision::Pour { at } => {
                    assert!(self.wear.lava_bucket, "poured with no lava bucket");
                    assert!(eye(self.body.feet).dist(Vec3::new(f64::from(at.x) + 0.5, f64::from(at.y) + 0.5, f64::from(at.z) + 0.5)) <= 4.5, "bucket out of reach");
                    assert!(self.grid.kind(at) == Kind::Air, "lava into {at:?}, which is not air");
                    let cells = super::bucket::flow(&self.grid, at);
                    for c in cells {
                        let d = (f64::from(c.x) + 0.5 - self.body.feet.x).hypot(f64::from(c.z) + 0.5 - self.body.feet.z);
                        assert!(d >= 1.5 || (c.y - feet_cell(self.body.feet).1).abs() > 1, "lava flows to the bot at {c:?}");
                        self.grid.set.insert(c, Kind::Hazard);
                    }
                    self.wear.lava_bucket = false;
                }
                Decision::Hold { face } => self.face(face),
                Decision::Dodge { walk, jump, face } => {
                    assert!(walk.0.hypot(walk.1) <= SPRINT_STEP + 1e-9, "dodged faster than a sprint");
                    if let Some(f) = face {
                        self.face(f);
                    }
                    direct = Some((walk, jump));
                }
                Decision::WallIn => {
                    let here = feet_cell(self.body.feet);
                    let centre = cell_feet(here);
                    (self.body.feet.x, self.body.feet.z) = (centre.x, centre.z);
                    for at in shell(here) {
                        self.grid.set.insert(at, Kind::Build);
                    }
                    walled = true;
                }
                Decision::Place { at } => {
                    self.place(at, tick, &mut last_place);
                    placed += 1;
                    busy = 3;
                }
                Decision::Eat => {
                    if ticks_eating == 0 {
                        ate += 1;
                    }
                    ticks_eating += 1;
                    exposed_ticks += u32::from(self.exposed());
                    if ticks_eating >= 32 {
                        ticks_eating = 0;
                        self.health = (self.health + 6.0).min(20.0);
                        self.me.food = (self.me.food + 6).min(20);
                    }
                }
                Decision::StopEat => {}
                Decision::Open { at } => {
                    assert!(self.grid.kind(at) == Kind::Build, "opened something that is not a placed block: {at:?}");
                    assert!(eye(self.body.feet).dist(Vec3::new(f64::from(at.x) + 0.5, f64::from(at.y) + 0.5, f64::from(at.z) + 0.5)) <= 4.5, "door out of reach");
                    self.grid.set.insert(at, Kind::Air);
                    busy = 3;
                }
                Decision::Done => {}
            }
            self.shield_total += u32::from(blocking);
            self.idle_shield += u32::from(blocking && self.flying.is_empty() && !self.mobs.iter().any(|a| a.mob.drawing));
            self.shield_ticks = if blocking { self.shield_ticks + 1 } else { 0 };
            let (walk, jump) = direct.unwrap_or_else(|| self.body.follow(&mut path, stride));
            assert!(walk.0.hypot(walk.1) <= SPRINT_STEP + 1e-9, "faster than a sprint");
            self.body.step(&self.grid, walk, jump || rising);
            let cell = feet_cell(self.body.feet);
            let under = self.grid.kind(BlockPos::new(cell.0, cell.1, cell.2));
            assert!(!matches!(under, Kind::Hazard | Kind::Water), "walked into {under:?} at {cell:?}");
            assert!(self.body.feet.y < f64::from(self.grid.floor) + 2.5 + f64::from(placed), "flying: {:?}", self.body.feet);
            if self.me.food >= 18 && tick % 80 == 0 {
                self.health = (self.health + 1.0).min(20.0);
            }
            since_swing += 1;
            act(&mut self);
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
        } else if self.mobs.is_empty() || (quiet && nearest >= ENGAGE) {
            End::Won
        } else if walled {
            End::Walled
        } else {
            End::TimeUp
        };
        Outcome { end, health: self.health.max(0.0), kills, swings, ticks: tick, blasts: self.blasts, taken: self.taken, arrow_hits: self.arrow_hits, moving_swings: self.moving_swings, block_at_draw: self.block_at_draw, loosed, shield_total: self.shield_total, idle_shield: self.idle_shield, wear: Box::new(self.wear), dead_end_entries: entries, nearest, worst_lookups: worst, feet: self.body.feet, ate, exposed_ticks, placed, aborted }
    }

    fn face(&mut self, point: Vec3) {
        self.yaw = look_at(eye(self.body.feet), point).0;
    }
}
