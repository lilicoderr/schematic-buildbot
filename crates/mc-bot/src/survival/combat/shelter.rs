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

fn melee(m: &Hostile) -> bool {
    matches!(m.kind(), MobKind::Zombie | MobKind::Spider)
}

fn blocked_by_mob(v: &View, p: BlockPos) -> bool {
    v.mobs.iter().any(|m| m.pos.horiz_dist(crate::world::Vec3::new(f64::from(p.x) + 0.5, m.pos.y, f64::from(p.z) + 0.5)) < DOORSTEP && (m.pos.y - f64::from(p.y)).abs() < 2.0)
}

/// Strike what is in reach of the door (charged weapon only), else stay put facing `at`.
fn hold_or_strike(v: &View, at: &Hostile) -> Decision {
    if v.charged() {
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

/// The shelter state machine: `None` outside a shelter (the normal fight logic decides).
pub fn step(v: &View, mem: &mut Memory) -> Option<Decision> {
    let c = feet_cell(v.feet);
    let shut = enclosed(v.grid, c);
    if !shut && mem.gap.is_empty() {
        return None;
    }
    let near: Vec<&Hostile> = v.mobs.iter().filter(|m| v.feet.dist(m.pos) < WATCH).collect();
    let nearest = near.iter().copied().min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))?;
    let ranged = near.iter().any(|m| !melee(m));
    let health = v.me.health;
    if !mem.gap.is_empty() {
        let weak = health < CLOSE_BELOW || ranged;
        let free: Vec<BlockPos> = mem.gap.iter().copied().filter(|p| is_air(v.grid, *p)).collect();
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
        return Some(hold_or_strike(v, nearest));
    }
    if v.has_food && v.me.food < 20 && health < 20.0 && super::survive::needs_food(v) {
        return Some(Decision::Eat);
    }
    if health >= OPEN_AT && !ranged && v.feet.dist(nearest.pos) < 10.0 {
        let door = door_toward(c, nearest);
        mem.gap = door.to_vec();
        return Some(Decision::Open { at: door[0] });
    }
    Some(Decision::Hold { face: nearest.center() })
}
