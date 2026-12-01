//! The priority arbiter (docs/SURVIVAL_RESEARCH.md item 3): each tick the duties that apply are
//! ranked by number, as AltoClef ranks its chains, and the highest one holds the body. The main
//! task is duty 0 and loses to everything. Projectiles are answered by blocking with the shield
//! (the fight code does it): there is no sidestep dodge.

use super::body::{Body, Fail, Res};
use super::ground::{carries, passable};
use super::guard::Guard;
use crate::nav::Cell;
use crate::survival::nether::dimension::Dim;
use crate::world::BlockPos;

pub const HAZARD: u32 = 100;
pub const FLEE: u32 = 80;
/// Walling in beats running (a cornered bot cannot outrun a zombie) but not a hazard.
pub const SHELTER: u32 = 75;
/// Blocks needed to wall in with.
pub const SEAL_BLOCKS: u32 = 4;
pub const DANGER: u32 = 70;
pub const AVOID: u32 = 68;
pub const BLOCK: u32 = 65;
pub const FIGHT: u32 = 65;
/// The owner's fight rule: a close hostile is fought above flight, shelter and keep-away.
pub const OWNER_FIGHT: u32 = 85;
/// Blocks within which a hostile is close enough for the owner's fight rule.
pub const FIGHT_CLOSE: f64 = 6.0;
/// Health at or under which the owner's fight rule does not apply (eat and regain first).
pub const OWNER_FIGHT_HEALTH: f32 = 6.0;
pub const EAT: u32 = 55;
pub const CREEPER_BASE: u32 = 50;

/// Hostiles this close count for the capacity formula (skeletons: [`ARCHER_RANGE`]).
pub const NEAR: f64 = 5.0;
pub const ARCHER_RANGE: f64 = 18.0;
/// Eat at or below this hunger, or hurt with the bar not full.
pub const EAT_HUNGER: i32 = 14;
pub const EAT_HURT: f32 = 14.0;
/// Overworld keep-away (owner's rules): a group of `GROUP` hostiles within `GROUP_RADIUS` of one
/// another is gone round, and so is a skeleton unless the bot wears full iron (or better) and has
/// a shield. Zones reach `KEEP_AWAY` from their mob; a bot within `MELEE` of one fights instead.
pub const GROUP: usize = 5;
pub const GROUP_RADIUS: f64 = 12.0;
pub const KEEP_AWAY: f64 = 16.0;
pub const MELEE: f64 = 2.5;
/// Extra cost of each step into a keep-away zone (a detour of up to this many steps per cell wins).
pub const ZONE_STEP: u32 = 40;
/// Path re-plans per walk when the mobs drift this far (blocks) from where the way was planned.
pub const AVOID_REPLANS: usize = 4;
pub const REPLAN_DRIFT: f64 = 3.0;
/// With a shield and an aimed skeleton, the bot blocks for `BLOCK_WINDOW` ticks, then goes on
/// round the mobs for `DETOUR_TICKS` ticks (no shield raised) before it may block again.
pub const BLOCK_WINDOW: u32 = 10;
pub const DETOUR_TICKS: u32 = 20;
/// Consecutive walk ticks of going round before the fight code gets `AVOID_REST_TICKS` ticks back
/// (followers cannot hold the bot in a detour for ever; the count carries over between walks).
pub const AVOID_MAX_TICKS: u32 = 60;
pub const AVOID_REST_TICKS: u32 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Duty {
    Hazard,
    Flee,
    /// Wall in with blocks and let the mobs be.
    Shelter,
    Danger,
    /// Go round a group or a skeleton instead of fighting it (see [`keep_away`]).
    Avoid,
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
    /// Keep-away applies: a keep-away mob is near and the bot can step off, not in melee.
    pub avoid: bool,
    /// A hostile within [`FIGHT_CLOSE`] blocks (or a skeleton aiming): the owner's fight rule applies.
    pub close: bool,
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
        Duty::Avoid => AVOID,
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
    up.push((Duty::Avoid, f.avoid));
    let mut best = (Duty::Task, 0);
    for (duty, on) in up {
        let p = priority(duty, f);
        if on && p > best.1 {
            best = (duty, p);
        }
    }
    // owner's fight rule: a hostile close (within reach, or a skeleton aiming) is fought head-on, not
    // fled, walled in or walked round. Exceptions: a lit creeper, health at 6 or less (regain first)
    let close = (t.hostiles > 0 || t.aimed || f.close) && !t.creeper && f.health > OWNER_FIGHT_HEALTH;
    if close && matches!(best.0, Duty::Flee | Duty::Shelter | Duty::Danger | Duty::Avoid) {
        return (Duty::Fight, OWNER_FIGHT);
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
        // the roof cell beside the bot comes from a jump (the bot cannot see its top face from the
        // floor); the roof over the bot then sits against that block's side
        let east = BlockPos::new(f.0 + 1, f.1 + 2, f.2);
        let over = BlockPos::new(f.0, f.1 + 2, f.2);
        if !solid(body, (east.x, east.y, east.z)) {
            match body.place_jump_at(item, east) {
                Ok(()) => any = true,
                Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        if !solid(body, (over.x, over.y, over.z)) {
            match body.place_at(item, over) {
                Ok(()) => any = true,
                Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(any)
}

/// Iron or better in all four armour slots, and a shield held.
pub fn full_iron_kit(worn: &[&str], shield: bool) -> bool {
    shield
        && ["helmet", "chestplate", "leggings", "boots"].iter().all(|kind| {
            worn.iter().any(|n| matches!(n.rsplit_once('_'), Some((tier, k)) if k == *kind && matches!(tier, "iron" | "diamond" | "netherite")))
        })
}

/// Horizontal distance between two cells.
pub fn horiz(a: Cell, b: Cell) -> f64 {
    f64::from((a.0 - b.0).pow(2) + (a.2 - b.2).pow(2)).sqrt()
}

/// Where the bot keeps away from now: skeletons (unless full iron with a shield) and every mob of
/// a group of `GROUP` within `GROUP_RADIUS` of one another. Empty where the rule does not apply:
/// in the Nether or End (blaze camp, dragon), in a datapack dimension, or inside a shelter.
pub fn keep_away<B: Body>(body: &B) -> Vec<Cell> {
    if matches!(body.dimension(), Some(Dim::Nether | Dim::End | Dim::Other)) || walled_in(body) {
        return Vec::new();
    }
    let foes = body.foes();
    let skeletons = !full_iron_kit(&body.worn_armor(), body.has_shield());
    foes.iter()
        .filter(|f| (f.skeleton && skeletons) || foes.iter().filter(|g| horiz(f.at, g.at) <= GROUP_RADIUS).count() >= GROUP)
        .map(|f| f.at)
        .collect()
}

thread_local! {
    /// Set by the walk when its cheapest way has to enter a keep-away zone (no detour exists).
    static NO_DETOUR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Recorded by the walk: `true` when the planned way must go through a zone (see `travel::go`).
pub fn set_no_detour(blocked: bool) {
    NO_DETOUR.with(|c| c.set(blocked));
}

fn no_detour() -> bool {
    NO_DETOUR.with(std::cell::Cell::get)
}

thread_local! {
    /// Walks in progress (nested `go` calls count too): keep-away applies only while one runs.
    static WALKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Held for the length of a walk (`travel::go`). Keep-away applies only while one is held, and
/// the no-detour flag is cleared when the outermost walk starts and ends, errors included.
pub struct WalkScope;

impl WalkScope {
    pub fn begin() -> Self {
        WALKS.with(|w| {
            if w.get() == 0 {
                set_no_detour(false);
            }
            w.set(w.get() + 1);
        });
        WalkScope
    }
}

impl Drop for WalkScope {
    fn drop(&mut self) {
        WALKS.with(|w| {
            w.set(w.get().saturating_sub(1));
            if w.get() == 0 {
                set_no_detour(false);
            }
        });
    }
}

/// Whether a walk is in progress on this thread.
pub fn walking() -> bool {
    WALKS.with(|w| w.get() > 0)
}

/// Whether a keep-away zone is in reach, the bot is out of melee, some step takes it further
/// from the nearest mob (cornered), and a detour exists (else the fight code keeps the body).
fn avoiding<B: Body>(body: &B, centers: &[Cell]) -> bool {
    let feet = body.feet();
    let near = |c: Cell| centers.iter().map(|k| horiz(*k, c)).fold(f64::MAX, f64::min);
    let here = near(feet);
    if centers.is_empty() || here > KEEP_AWAY || here <= MELEE || no_detour() {
        return false;
    }
    MOVES
        .iter()
        .flat_map(|d| [0, -1, 1].map(|y| (feet.0 + d.0, feet.1 + y, feet.2 + d.1)))
        .any(|c| standable(body, c) && !hazard_at(body, c) && near(c) > here)
}

/// Whether `c` lies in a keep-away zone (within `KEEP_AWAY` of one of the mobs `centers`).
pub fn in_zone(centers: &[Cell], c: Cell) -> bool {
    centers.iter().any(|k| horiz(*k, c) <= KEEP_AWAY)
}

/// Whether the keep-away zones moved enough since they were planned round to re-plan the way.
pub fn drifted(planned: &[Cell], now: &[Cell]) -> bool {
    planned.len() != now.len() || planned.iter().zip(now).any(|(a, b)| horiz(*a, *b) > REPLAN_DRIFT)
}

fn facts<B: Body>(body: &B) -> Facts {
    let centers = keep_away(body);
    // going round mobs is a walk's business: stationary tasks fight as they always did
    let avoid = walking() && avoiding(body, &centers);
    let feet = body.feet();
    let close = body.foes().iter().any(|f| horiz(f.at, feet) <= FIGHT_CLOSE);
    Facts { hazard: hazard_at(body, feet), health: body.health(), hunger: body.food(), armor: body.armor_points(), threat: body.threat(), night: body.is_night(), blocks: blocks(body), avoid, close }
}

/// The arbiter between the loop and the combat guard: it takes the body for the duties of its
/// own (hazards, running away, a meal) and hands the rest to `inner`.
pub struct Arbiter<G> {
    pub inner: G,
    pub last: Duty,
    pub note: Option<String>,
    fled: u32,
    /// Ticks in a row the shield went up against an aimed skeleton (see `BLOCK_WINDOW`).
    aimed_for: u32,
    /// Ticks of detour still owed before the shield may go up again (see `DETOUR_TICKS`).
    detour_left: u32,
    /// Consecutive walk ticks spent going round (see `AVOID_MAX_TICKS`).
    avoid_run: u32,
    /// Ticks left with the detour off after a long run or a hit while going round.
    avoid_off: u32,
    /// Health at the last tick, to see a hit taken while going round.
    prev_health: f32,
}

impl<G> Arbiter<G> {
    pub fn new(inner: G) -> Self {
        Arbiter { inner, last: Duty::Task, note: None, fled: 0, aimed_for: 0, detour_left: 0, avoid_run: 0, avoid_off: 0, prev_health: f32::MAX }
    }
}

impl<B: Body, G: Guard<B>> Guard<B> for Arbiter<G> {
    fn watch(&mut self, body: &mut B) -> Res<bool> {
        let mut f = facts(body);
        // a usable shield against an aimed skeleton beats going round it, for a bounded window
        let detouring = self.detour_left > 0;
        self.detour_left = self.detour_left.saturating_sub(1);
        if f.threat.aimed && body.has_shield() && !detouring {
            f.avoid = false;
        }
        // hit while going round: the old fight behaviour for a while
        if self.last == Duty::Avoid && f.health < self.prev_health {
            self.avoid_off = AVOID_REST_TICKS;
        }
        self.prev_health = f.health;
        // going round for too long in a row: the fight code gets its turn
        if self.avoid_off > 0 {
            self.avoid_off -= 1;
            f.avoid = false;
        } else if f.avoid {
            self.avoid_run += 1;
            if self.avoid_run > AVOID_MAX_TICKS {
                self.avoid_run = 0;
                self.avoid_off = AVOID_REST_TICKS;
                f.avoid = false;
            }
        } else if walking() {
            self.avoid_run = 0;
        }
        let (duty, number) = pick(&f);
        if duty != self.last {
            self.note = Some(format!("duty {duty:?} ({number}), health {:.0}, {} hostile(s)", f.health, f.threat.hostiles));
        }
        self.last = duty;
        if duty == Duty::Block && f.threat.aimed {
            self.aimed_for += 1;
            if self.aimed_for >= BLOCK_WINDOW {
                self.aimed_for = 0;
                self.detour_left = DETOUR_TICKS;
            }
        } else {
            self.aimed_for = 0;
        }
        let fleeing = matches!(duty, Duty::Flee | Duty::Danger);
        self.fled = if fleeing { self.fled + 1 } else { 0 };
        // going round a group or a skeleton: the travel plans the way round and no fight starts
        if duty == Duty::Avoid {
            return Ok(false);
        }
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

#[cfg(test)]
#[path = "keep_away_tests.rs"]
mod keep_away_tests;
