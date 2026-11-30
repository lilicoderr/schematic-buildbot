//! The priority arbiter (docs/SURVIVAL_RESEARCH.md item 3): each tick the duties that apply are
//! ranked by number, as AltoClef ranks its chains, and the highest one holds the body. The main
//! task is duty 0 and loses to everything. Projectiles are answered by blocking with the shield
//! (the fight code does it): there is no sidestep dodge.

use super::body::{Body, Fail, Res};
use super::ground::{carries, passable};
use super::guard::Guard;
use crate::nav::Cell;
use crate::world::BlockPos;

pub const HAZARD: u32 = 100;
pub const FLEE: u32 = 80;
/// Walling in beats running (a cornered bot cannot outrun a zombie) but not a hazard.
pub const SHELTER: u32 = 75;
/// Blocks needed to wall in with.
pub const SEAL_BLOCKS: u32 = 4;
pub const DANGER: u32 = 70;
pub const BLOCK: u32 = 65;
pub const FIGHT: u32 = 65;
pub const EAT: u32 = 55;
pub const CREEPER_BASE: u32 = 50;

/// Hostiles this close count for the capacity formula (skeletons: [`ARCHER_RANGE`]).
pub const NEAR: f64 = 5.0;
pub const ARCHER_RANGE: f64 = 18.0;
/// Eat at or below this hunger, or hurt with the bar not full.
pub const EAT_HUNGER: i32 = 14;
pub const EAT_HURT: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Duty {
    Hazard,
    Flee,
    /// Wall in with blocks and let the mobs be.
    Shelter,
    Danger,
    /// Shield up against an aimed skeleton.
    Block,
    Fight,
    Creeper,
    Eat,
    Task,
}

/// What the body sees of the mobs around it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Threat {
    /// Non-creeper hostiles close enough to count (5 blocks, 18 for skeletons).
    pub hostiles: u32,
    pub nearest: Option<Cell>,
    /// A creeper is near; `fuse` 0..=1 is how far the lit one has swelled.
    pub creeper: bool,
    pub fuse: f32,
    /// A skeleton in bow range is drawing at the bot.
    pub aimed: bool,
    /// Wither skeleton close: dangerous at any health.
    pub wither: bool,
    /// Damage of the best weapon carried (fist: 1).
    pub sword_damage: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    pub hazard: bool,
    pub health: f32,
    pub hunger: i32,
    pub armor: u32,
    pub threat: Threat,
    pub night: bool,
    /// Building blocks carried.
    pub blocks: u32,
}

/// How many hostiles the bot can take on: AltoClef's `canDealWith`.
pub fn capacity(armor: u32, sword_damage: f32) -> u32 {
    (armor as f32 * 3.6 / 20.0 + sword_damage * 0.8 - 1e-4).ceil() as u32 + 1
}

/// Whether the bot is too weak for what is near. The third AltoClef rule (little armor, health
/// under 18) only counts against two or more, or every early zombie would be run from.
pub fn in_danger(armor: u32, health: f32, hostiles: u32) -> bool {
    hostiles > 0
        && ((armor <= 15 && health < 3.0) || (armor < 10 && health < 10.0) || (armor < 5 && health < 18.0 && hostiles >= 2))
}

/// The number a duty holds the body at.
pub fn priority(duty: Duty, f: &Facts) -> u32 {
    match duty {
        Duty::Hazard => HAZARD,
        Duty::Flee => FLEE,
        Duty::Shelter => SHELTER,
        Duty::Danger => DANGER,
        Duty::Block => BLOCK,
        Duty::Fight => FIGHT,
        Duty::Creeper => CREEPER_BASE + (f.threat.fuse.clamp(0.0, 1.0) * 50.0) as u32,
        Duty::Eat => EAT,
        Duty::Task => 0,
    }
}

fn wants_eat(f: &Facts) -> bool {
    let run_instead = f.health < 3.0 && f.hunger < 6 && f.threat.hostiles > 0;
    !run_instead && (f.hunger <= EAT_HUNGER || (f.health < EAT_HURT && f.hunger < 20))
}

/// The duty that holds the body, and its number. Ties go to the earlier one in this list.
pub fn pick(f: &Facts) -> (Duty, u32) {
    let t = &f.threat;
    let mut up = vec![(Duty::Hazard, f.hazard), (Duty::Eat, wants_eat(f)), (Duty::Task, true)];
    up.push((Duty::Danger, t.wither || in_danger(f.armor, f.health, t.hostiles)));
    up.push((Duty::Block, t.aimed));
    up.push((Duty::Creeper, t.creeper));
    let strong = t.hostiles > 0 && capacity(f.armor, t.sword_damage) > t.hostiles;
    up.push((Duty::Fight, strong));
    up.push((Duty::Flee, t.hostiles > 0 && !strong));
    let weak_night = f.night && f.armor < super::care::NIGHT_ARMOR && (t.hostiles >= 2 || f.health < 14.0);
    let dangerous = !strong || in_danger(f.armor, f.health, t.hostiles) || weak_night;
    up.push((Duty::Shelter, t.hostiles > 0 && f.blocks >= SEAL_BLOCKS && dangerous));
    let mut best = (Duty::Task, 0);
    for (duty, on) in up {
        let p = priority(duty, f);
        if on && p > best.1 {
            best = (duty, p);
        }
    }
    best
}

const MOVES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
/// Steps taken per tick when fleeing, and ticks of fleeing in a row before the fight code gets
/// the bot back (a mob that keeps up cannot be outrun for ever).
const FLEE_STEPS: usize = 8;
const FLEE_TICKS: u32 = 10;

fn named(body: &impl Body, c: Cell) -> &'static str {
    body.block(BlockPos::new(c.0, c.1, c.2)).unwrap_or("stone")
}

/// Standing in lava or fire, lava right beside feet or head, or lava over the head.
pub fn hazard_at(body: &impl Body, feet: Cell) -> bool {
    let bad = |c: Cell| matches!(named(body, c), "lava" | "fire" | "soul_fire");
    let up = |c: Cell, n: i32| (c.0, c.1 + n, c.2);
    bad(feet)
        || bad(up(feet, 1))
        || bad(up(feet, 2))
        || MOVES.iter().any(|d| [0, 1].iter().any(|&y| bad((feet.0 + d.0, feet.1 + y, feet.2 + d.1))))
}

fn standable(body: &impl Body, c: Cell) -> bool {
    passable(named(body, c)) && passable(named(body, (c.0, c.1 + 1, c.2))) && carries(named(body, (c.0, c.1 - 1, c.2)))
}

fn dist2(a: Cell, b: Cell) -> i32 {
    (a.0 - b.0).pow(2) + (a.2 - b.2).pow(2)
}

/// One step to a neighbouring cell that is no hazard, the best by `score` first; `true` if made.
fn step_to<B: Body>(body: &mut B, score: impl Fn(Cell) -> i32, min: i32) -> Res<bool> {
    let feet = body.feet();
    let mut cells: Vec<Cell> = MOVES
        .iter()
        .flat_map(|d| [0, -1, 1].map(|y| (feet.0 + d.0, feet.1 + y, feet.2 + d.1)))
        .filter(|&c| standable(body, c) && !hazard_at(body, c) && score(c) > min)
        .collect();
    cells.sort_by_key(|&c| std::cmp::Reverse(score(c)));
    for c in cells {
        match body.step(c) {
            Ok(()) => return Ok(true),
            Err(Fail::Soft(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(false)
}

fn get_out<B: Body>(body: &mut B) -> Res<bool> {
    step_to(body, |_| 1, 0)
}

fn run_away<B: Body>(body: &mut B, from: Cell) -> Res<bool> {
    let mut moved = false;
    for _ in 0..FLEE_STEPS {
        let here = dist2(body.feet(), from);
        if !step_to(body, |c| dist2(c, from), here)? {
            break;
        }
        moved = true;
    }
    Ok(moved)
}

fn blocks(body: &impl Body) -> u32 {
    let inv = body.carried();
    super::ctx::SCAFFOLD.iter().filter_map(|s| inv.items.get(*s)).sum()
}

fn solid(body: &impl Body, c: Cell) -> bool {
    !passable(named(body, c))
}

/// Foot and head cells on all four sides, and the roof, are solid.
pub fn walled_in(body: &impl Body) -> bool {
    let f = body.feet();
    MOVES.iter().all(|d| solid(body, (f.0 + d.0, f.1, f.2 + d.1)) && solid(body, (f.0 + d.0, f.1 + 1, f.2 + d.1))) && solid(body, (f.0, f.1 + 2, f.2))
}

/// Wall the four sides in and lay the roof (on a wall top first); `true` if anything was placed.
fn seal_in<B: Body>(body: &mut B) -> Res<bool> {
    if walled_in(body) {
        return Ok(false);
    }
    let f = body.feet();
    let mut any = false;
    for d in MOVES {
        match body.wall_off((f.0 + d.0 * 2, f.1, f.2 + d.1 * 2)) {
            Ok(()) => any = true,
            Err(Fail::Soft(_)) => {}
            Err(e) => return Err(e),
        }
    }
    let inv = body.carried();
    if let Some(item) = super::ctx::SCAFFOLD.iter().copied().find(|s| inv.items.get(*s).is_some_and(|n| *n > 0)) {
        for p in [BlockPos::new(f.0 + 1, f.1 + 2, f.2), BlockPos::new(f.0, f.1 + 2, f.2)] {
            if !solid(body, (p.x, p.y, p.z)) {
                match body.place_at(item, p) {
                    Ok(()) => any = true,
                    Err(Fail::Soft(_)) => {}
                    Err(e) => return Err(e),
                }
            }
        }
    }
    Ok(any)
}

fn facts<B: Body>(body: &B) -> Facts {
    Facts { hazard: hazard_at(body, body.feet()), health: body.health(), hunger: body.food(), armor: body.armor_points(), threat: body.threat(), night: body.is_night(), blocks: blocks(body) }
}

/// The arbiter between the loop and the combat guard: it takes the body for the duties of its
/// own (hazards, running away, a meal) and hands the rest to `inner`.
pub struct Arbiter<G> {
    pub inner: G,
    pub last: Duty,
    pub note: Option<String>,
    fled: u32,
}

impl<G> Arbiter<G> {
    pub fn new(inner: G) -> Self {
        Arbiter { inner, last: Duty::Task, note: None, fled: 0 }
    }
}

impl<B: Body, G: Guard<B>> Guard<B> for Arbiter<G> {
    fn watch(&mut self, body: &mut B) -> Res<bool> {
        let f = facts(body);
        let (duty, number) = pick(&f);
        if duty != self.last {
            self.note = Some(format!("duty {duty:?} ({number}), health {:.0}, {} hostile(s)", f.health, f.threat.hostiles));
        }
        self.last = duty;
        let fleeing = matches!(duty, Duty::Flee | Duty::Danger);
        self.fled = if fleeing { self.fled + 1 } else { 0 };
        let acted = match duty {
            Duty::Hazard => get_out(body)?,
            Duty::Flee | Duty::Danger if self.fled <= FLEE_TICKS => match f.threat.nearest {
                Some(from) => run_away(body, from)?,
                None => false,
            },
            Duty::Shelter => seal_in(body)?,
            Duty::Eat => {
                match body.eat() {
                    Ok(()) | Err(Fail::Soft(_)) => {}
                    Err(e) => return Err(e),
                }
                false
            }
            _ => false,
        };
        if acted {
            return Ok(true);
        }
        self.inner.watch(body)
    }

    fn allows_eating(&self) -> bool {
        self.last == Duty::Task
    }

    fn take_note(&mut self) -> Option<String> {
        self.note.take()
    }
}

#[cfg(test)]
#[path = "arbiter_tests.rs"]
mod tests;
