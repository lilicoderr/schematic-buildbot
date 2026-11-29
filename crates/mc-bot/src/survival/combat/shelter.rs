//! What to do once walled in: heal behind the walls, keep out of a blast and out of arrows,
//! then open a one-cell-wide door so that the melee mobs come in one at a time, and shut it
//! again. Pure decisions over the [`View`]; the blocks come back in `Fighter::clean_up_blocks`.

use super::field::SIDES;
use super::grid::{Grid, Kind};
use super::mobs::{Hostile, MobKind};
use super::view::{Decision, Memory, View};
use crate::nav::{feet_cell, Cell};
use crate::world::BlockPos;

/// Open the door at this health or above, close it again below `CLOSE_BELOW`.
pub const OPEN_AT: f32 = 16.0;
pub const CLOSE_BELOW: f32 = 11.0;
/// Mobs farther than this are not waited for.
const WATCH: f64 = 20.0;
/// A mob this close to a door cell makes placing a block there impossible.
const DOORSTEP: f64 = 1.1;

/// Every side at foot and head height and the roof are solid.
pub fn enclosed(grid: &dyn Grid, c: Cell) -> bool {
    let solid = |x: i32, y: i32, z: i32| grid.kind(BlockPos::new(x, y, z)).is_solid();
    SIDES.iter().all(|s| solid(c.0 + s.0, c.1, c.2 + s.1) && solid(c.0 + s.0, c.1 + 1, c.2 + s.1)) && solid(c.0, c.1 + 2, c.2)
}

/// The foot and head cell of the side that faces `mob`.
pub fn door_toward(c: Cell, mob: &Hostile) -> [BlockPos; 2] {
    let (dx, dz) = (mob.pos.x - (f64::from(c.0) + 0.5), mob.pos.z - (f64::from(c.2) + 0.5));
    let (sx, sz) = if dx.abs() >= dz.abs() { (dx.signum() as i32, 0) } else { (0, dz.signum() as i32) };
    [BlockPos::new(c.0 + sx, c.1, c.2 + sz), BlockPos::new(c.0 + sx, c.1 + 1, c.2 + sz)]
}

fn is_air(grid: &dyn Grid, p: BlockPos) -> bool {
    grid.kind(p) == Kind::Air
}


fn blocked_by_mob(v: &View, p: BlockPos) -> bool {
    v.mobs.iter().any(|m| m.pos.horiz_dist(crate::world::Vec3::new(f64::from(p.x) + 0.5, m.pos.y, f64::from(p.z) + 0.5)) < DOORSTEP && (m.pos.y - f64::from(p.y)).abs() < 2.0)
}

/// Strike what is in reach of the door (charged weapon only), else stay put facing `at`.
fn hold_or_strike(v: &View, at: &Hostile) -> Decision {
    // with the bow in hand the sword is taken up first (that restarts its charge)
    if v.charged() && !v.bow.in_hand {
        let hit = v.mobs.iter().filter(|m| !v.sweeping || super::gear::sweep_safe(m.pos, v.bystanders)).find_map(|m| super::sight::hit_point(v.grid, v.feet, m).map(|aim| (m, aim)));
        if let Some((m, aim)) = hit {
            return Decision::Strike { id: m.id(), aim, sprint: false, path: Vec::new() };
        }
    }
    if v.me.shield && at.in_melee_of(v.feet, 0.9) {
        return Decision::Block { face: at.center(), path: Vec::new() };
    }
    Decision::Hold { face: at.center() }
}

/// Waited this many decisions (20 a second) with no fewer threats: leave by the far side.
pub const MAX_WAIT: u32 = 700;
/// Archers this close stand at the wall: they can be fought at the door.
const AT_THE_WALL: f64 = 5.0;
/// Decisions an escape run may take before the normal fight logic is back in charge.
const ESCAPE_RUN: u32 = 60;

/// Something that can hurt through a closed door: a creeper near or an archer at a distance.
fn ranged_danger(v: &View) -> bool {
    v.mobs.iter().any(|m| match m.kind() {
        MobKind::Creeper => v.feet.dist(m.pos) < 9.0,
        MobKind::Skeleton => v.feet.dist(m.pos) > AT_THE_WALL && v.feet.dist(m.pos) < WATCH,
        _ => false,
    })
}

/// The foot and head cell of the side farthest from the mobs.
fn door_away(c: Cell, mobs: &[&Hostile]) -> [BlockPos; 2] {
    let n = mobs.len().max(1) as f64;
    let (cx, cz) = (mobs.iter().map(|m| m.pos.x).sum::<f64>() / n, mobs.iter().map(|m| m.pos.z).sum::<f64>() / n);
    let (dx, dz) = (f64::from(c.0) + 0.5 - cx, f64::from(c.2) + 0.5 - cz);
    let (sx, sz) = if dx.abs() >= dz.abs() { (if dx >= 0.0 { 1 } else { -1 }, 0) } else { (0, if dz >= 0.0 { 1 } else { -1 }) };
    [BlockPos::new(c.0 + sx, c.1, c.2 + sz), BlockPos::new(c.0 + sx, c.1 + 1, c.2 + sz)]
}

fn forget(mem: &mut Memory) {
    mem.gap.clear();
    mem.window = None;
    mem.escaping = false;
    mem.shelter_cell = None;
    (mem.shelter_ticks, mem.shelter_threats) = (0, 0);
    mem.phase = "";
}

/// Breaking out: open the far side, then run along a way that leads away.
fn escape(v: &View, mem: &mut Memory, near: &[&Hostile]) -> Option<Decision> {
    let c = feet_cell(v.feet);
    if mem.gap.is_empty() {
        mem.gap = door_away(c, near).to_vec();
        mem.escaping = true;
        mem.shelter_ticks = 0;
    }
    mem.phase = "escape";
    if let Some(p) = mem.gap.iter().find(|p| v.grid.kind(**p).is_solid()) {
        return Some(Decision::Open { at: *p });
    }
    if mem.shelter_ticks > ESCAPE_RUN {
        forget(mem);
        return None;
    }
    match super::escape::retreat_path(v.grid, c, v.mobs, 20) {
        Some(path) => Some(Decision::Move { path, face: None, sprint: true, why: super::view::Why::Flee }),
        None => Some(Decision::Hold { face: near.first()?.center() }),
    }
}

/// A skeleton that sees the bot has drawn long enough that its arrow is on the way.
fn arrow_coming(v: &View) -> bool {
    v.mobs.iter().any(|m| m.kind() == MobKind::Skeleton && m.drawing && m.draw_ticks >= 12 && super::sight::mob_sees(v.grid, m, v.feet))
}

/// Shoot through a one-cell window at eye height; shut it when an arrow comes, open it after.
fn window(v: &View, mem: &mut Memory, near: &[&Hostile]) -> Option<Decision> {
    if !v.bow.have || v.bow.arrows < 3 {
        return None;
    }
    let target = near.iter().copied().filter(|m| m.kind() == MobKind::Skeleton).min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))?;
    let w = mem.window.unwrap_or_else(|| door_toward(feet_cell(v.feet), target)[1]);
    mem.window = Some(w);
    mem.phase = "window";
    if is_air(v.grid, w) {
        if (arrow_coming(v) || v.me.health < CLOSE_BELOW) && !blocked_by_mob(v, w) {
            mem.phase = "window shut";
            return Some(Decision::Place { at: w });
        }
        let targets: Vec<&Hostile> = near.to_vec();
        return Some(super::bowplay::shoot(v, &targets).unwrap_or_else(|| hold_or_strike(v, target)));
    }
    if arrow_coming(v) || v.me.health < OPEN_AT {
        return Some(Decision::Hold { face: target.center() });
    }
    Some(Decision::Open { at: w })
}

/// The door phase: the door is open, being opened or being shut again.
fn door(v: &View, mem: &mut Memory, nearest: &Hostile, ranged: bool) -> Option<Decision> {
    let weak = v.me.health < CLOSE_BELOW || ranged;
    let free: Vec<BlockPos> = mem.gap.iter().copied().filter(|p| is_air(v.grid, *p)).collect();
    mem.phase = if weak { "door shut" } else { "door fight" };
    if weak {
        if free.is_empty() {
            mem.gap.clear();
            return Some(Decision::Hold { face: nearest.center() });
        }
        if let Some(p) = free.iter().find(|p| !blocked_by_mob(v, **p)) {
            return Some(Decision::Place { at: *p });
        }
        return Some(hold_or_strike(v, nearest));
    }
    if let Some(p) = mem.gap.iter().find(|p| v.grid.kind(**p).is_solid()) {
        return Some(Decision::Open { at: *p });
    }
    Some(hold_or_strike(v, nearest))
}

/// The shelter state machine: `None` outside a shelter (the normal fight logic decides).
pub fn step(v: &View, mem: &mut Memory) -> Option<Decision> {
    let c = feet_cell(v.feet);
    if mem.shelter_cell.is_some_and(|s| s != c) {
        forget(mem);
    }
    if !enclosed(v.grid, c) && mem.gap.is_empty() && mem.window.is_none() {
        return None;
    }
    mem.shelter_cell.get_or_insert(c);
    mem.shelter_ticks += 1;
    let near: Vec<&Hostile> = v.mobs.iter().filter(|m| v.feet.dist(m.pos) < WATCH).collect();
    let nearest = near.iter().copied().min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))?;
    // fewer threats than before: the wait is paying off, start the count again
    if mem.shelter_threats == 0 || near.len() < mem.shelter_threats {
        (mem.shelter_threats, mem.shelter_ticks) = (near.len(), 0);
    }
    if mem.escaping {
        return escape(v, mem, &near);
    }
    // waited long enough with no fewer threats (a window that gets nowhere counts too): break out
    if mem.shelter_ticks > MAX_WAIT && mem.gap.is_empty() {
        return escape(v, mem, &near);
    }
    let (ranged, health) = (ranged_danger(v), v.me.health);
    if !mem.gap.is_empty() {
        return door(v, mem, nearest, ranged);
    }
    if mem.window.is_some_and(|w| is_air(v.grid, w)) && health >= CLOSE_BELOW {
        return window(v, mem, &near);
    }
    if mem.window.is_some_and(|w| is_air(v.grid, w)) {
        mem.phase = "window shut";
        return mem.window.map(|at| Decision::Place { at });
    }
    if v.has_food && v.me.food < 20 && health < 20.0 && super::survive::needs_food(v) && near.iter().all(|m| !(m.kind() == MobKind::Creeper && m.swelling)) {
        mem.phase = "eat";
        return Some(Decision::Eat);
    }
    if health < OPEN_AT {
        mem.phase = "heal";
        return Some(Decision::Hold { face: nearest.center() });
    }
    if !ranged && v.feet.dist(nearest.pos) < 10.0 && near.iter().all(|m| m.kind() != MobKind::Creeper) {
        let d = door_toward(c, nearest);
        mem.gap = d.to_vec();
        mem.phase = "door open";
        return Some(Decision::Open { at: d[0] });
    }
    if let Some(d) = window(v, mem, &near) {
        return Some(d);
    }
    if mem.shelter_ticks > MAX_WAIT {
        return escape(v, mem, &near);
    }
    mem.phase = "wait";
    Some(Decision::Hold { face: nearest.center() })
}
