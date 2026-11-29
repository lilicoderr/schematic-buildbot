//! Routes the decision asks for: toward a target, to a fighting position, out of sight.

use super::deadend::is_dead_end;
use super::escape::{dark, escape_path, nearest, passable};
use super::field::{near_drop, Flood};
use super::mobs::{Hostile, MobKind};
use super::sight::{hit_point, mob_sees};
use super::spot::{allowed, choose, cover, creeper_trap};
use super::view::{Memory, View};
use crate::nav::{cell_feet, feet_cell, Cell};
use crate::world::Vec3;

/// Decisions a chosen spot is kept for while it stays acceptable.
const SPOT_LIFE: u32 = 60;

/// A route to the nearest cell the target can be hit from, past no other mob and into no trap.
pub fn approach(v: &View, target: &Hostile) -> Option<Vec<Cell>> {
    approach_past(v, target, &|_| true)
}

/// As [`approach`], but only creepers are given a berth on the way: for a crowd so tight that
/// no way to any of them keeps clear of the others.
pub fn approach_through(v: &View, target: &Hostile) -> Option<Vec<Cell>> {
    approach_past(v, target, &|m| m.kind() == MobKind::Creeper)
}

fn approach_past(v: &View, target: &Hostile, avoid: &dyn Fn(&Hostile) -> bool) -> Option<Vec<Cell>> {
    let from = feet_cell(v.feet);
    let others: Vec<Hostile> = v.mobs.iter().filter(|m| m.id() != target.id() && avoid(m)).cloned().collect();
    let flood = Flood::run(v.grid, from, 28, &|c| passable(from, c, &others));
    let floor = if target.kind() == MobKind::Creeper { 3.15 } else { 1.8 };
    let reaches = |c: Cell| {
        let feet = cell_feet(c);
        feet.horiz_dist(target.pos) >= floor && hit_point(v.grid, feet, target).is_some()
    };
    let goal = flood.order.iter().copied().filter(|c| reaches(*c)).take(6).find(|&c| allowed(v.grid, from, c, v.mobs));
    // too far to reach this time: head for the reachable cell nearest to it
    let near = || {
        let gap = |c: &Cell| cell_feet(*c).horiz_dist(target.pos);
        let mut cells: Vec<Cell> = flood.order.iter().copied().filter(|c| gap(c) >= floor && gap(c) < gap(&from) - 0.5).collect();
        cells.sort_by(|a, b| gap(a).total_cmp(&gap(b)));
        cells.into_iter().take(6).find(|&c| allowed(v.grid, from, c, v.mobs))
    };
    // inside the goal cell but off its middle still has a way to go: reach is measured from there
    let off_centre = cell_feet(from).horiz_dist(v.feet) > 0.12;
    goal.or_else(near).map(|c| flood.path(c)).filter(|p| p.len() > 1 || off_centre)
}

/// The route to the fighting position, remembered so the bot does not dither. A spot is dropped
/// as soon as it loses its way out.
pub fn take_spot(v: &View, mem: &mut Memory) -> Option<Vec<Cell>> {
    let from = feet_cell(v.feet);
    mem.spot_age += 1;
    if let Some(spot) = mem.spot {
        let keep = mem.spot_age < SPOT_LIFE;
        if spot == from && !creeper_trap(v.grid, from, v.mobs) && escape_path(v.grid, from, v.mobs).is_some() && (keep || allowed(v.grid, from, from, v.mobs)) {
            return Some(vec![from]);
        }
        if keep && spot != from {
            let flood = Flood::run(v.grid, from, 16, &|c| passable(from, c, v.mobs));
            if flood.dist(spot).is_some() && allowed(v.grid, from, spot, v.mobs) {
                return Some(flood.path(spot));
            }
        }
    }
    let path = choose(v.grid, from, v.mobs, 12)?;
    mem.spot = path.last().copied();
    mem.spot_age = 0;
    Some(path)
}

/// Melee mobs this near count toward a ring around the bot, and toward a way out of it.
const RING_RANGE: f64 = 12.0;
const SIDE_RANGE: f64 = 20.0;

/// (melee mobs within `range`, whether two of them come from sides more than about 110 degrees
/// apart).
fn sides(feet: Vec3, mobs: &[Hostile], range: f64) -> (usize, bool) {
    let bearings: Vec<(f64, f64)> = mobs
        .iter()
        .filter(|m| matches!(m.kind(), MobKind::Zombie | MobKind::Spider) && feet.horiz_dist(m.pos) < range)
        .map(|m| {
            let (dx, dz) = (m.pos.x - feet.x, m.pos.z - feet.z);
            let d = dx.hypot(dz).max(1e-9);
            (dx / d, dz / d)
        })
        .collect();
    let apart = bearings.iter().enumerate().any(|(i, a)| bearings[i + 1..].iter().any(|b| a.0 * b.0 + a.1 * b.1 < -0.35));
    (bearings.len(), apart)
}

/// Surrounded with no wall to cover the back: standing still lets the ring close. The way to the
/// nearest safe cell from which they all come from one side.
pub fn break_out(v: &View) -> Option<Vec<Cell>> {
    let from = feet_cell(v.feet);
    let (count, apart) = sides(v.feet, v.mobs, RING_RANGE);
    if count < 3 || !apart || cover(v.grid, from, v.mobs).0 {
        return None;
    }
    let flood = Flood::run(v.grid, from, 20, &|c| passable(from, c, v.mobs));
    let goal = flood
        .order
        .iter()
        .copied()
        .filter(|&c| !sides(cell_feet(c), v.mobs, SIDE_RANGE).1 && nearest(c, v.mobs) >= 3.0 && !near_drop(v.grid, c))
        .take(8)
        .find(|&c| !dark(v.grid, from, c) && !is_dead_end(v.grid, c) && escape_path(v.grid, c, v.mobs).is_some());
    goal.map(|c| flood.path(c)).filter(|p| p.len() > 1)
}

/// The nearest cell that at most one skeleton sees (preferably the nearest skeleton alone).
pub fn cover_from_archers(v: &View) -> Option<Vec<Cell>> {
    let from = feet_cell(v.feet);
    let flood = Flood::run(v.grid, from, 12, &|c| passable(from, c, v.mobs));
    let seen_by = |c: Cell| {
        let feet = cell_feet(c);
        v.mobs.iter().filter(|m| m.kind() == MobKind::Skeleton && mob_sees(v.grid, m, feet)).count()
    };
    let mut cells: Vec<(usize, u32, Cell)> =
        flood.order.iter().copied().map(|c| (seen_by(c), flood.dist(c).unwrap_or(0), c)).filter(|c| c.0 <= 1).collect();
    // one in sight beats none: the fight goes on
    cells.sort_by_key(|c| (1 - c.0, c.1));
    cells.into_iter().take(30).find(|c| allowed(v.grid, from, c.2, v.mobs)).map(|c| flood.path(c.2)).filter(|p| p.len() > 1)
}
