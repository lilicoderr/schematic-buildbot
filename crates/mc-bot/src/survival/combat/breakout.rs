//! Plan B before all others: surrounded by melee mobs, do not block or stand and trade. Ignore
//! the hits, pick the thinnest side (fewest mobs, least archer fire, never toward a creeper),
//! sprint out along it, and knock a single blocker back with a sprinting swing on the way.

use super::deadend::is_dead_end;
use super::exposure::seen_by;
use super::field::steps;
use super::grid::Grid;
use super::mobs::{Hostile, MobKind};
use super::sight::hit_point;
use super::view::{Decision, View, Why};
use crate::nav::{cell_feet, feet_cell, Cell};

/// Melee mobs this many within `CLOSE` blocks make a ring.
pub const RING: usize = 3;
pub const CLOSE: f64 = 2.0;
/// A creeper blast reaches this far; a path nearer than this to one is no way out.
pub const BLAST: f64 = 4.0;
const DIRS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
const LEN: usize = 6;
/// A direction already taken is kept unless another is this much cheaper.
const STICK: i32 = 3;

fn melee(m: &Hostile) -> bool {
    !matches!(m.kind(), MobKind::Skeleton | MobKind::Creeper)
}

/// Melee mobs within `CLOSE`, or three of the four sides shut with one at the door.
pub fn surrounded(v: &View) -> bool {
    let near = |r: f64| v.mobs.iter().filter(|m| melee(m) && v.feet.horiz_dist(m.pos) < r && (m.pos.y - v.feet.y).abs() < 1.5).count();
    if near(CLOSE) >= RING {
        return true;
    }
    let c = feet_cell(v.feet);
    let shut = super::field::SIDES
        .iter()
        .filter(|s| {
            let p = crate::world::BlockPos::new(c.0 + s.0, c.1, c.2 + s.1);
            v.grid.kind(p).is_solid() || v.mobs.iter().any(|m| melee(m) && m.pos.horiz_dist(cell_feet((p.x, p.y, p.z))) < 1.0)
        })
        .count();
    shut >= 3 && near(CLOSE + 1.0) >= RING
}

/// A walk of up to `LEN` cells along `d` (a staircase for the diagonals).
fn line(grid: &dyn Grid, from: Cell, d: (i32, i32)) -> Option<Vec<Cell>> {
    let mut path = vec![from];
    for i in 0..LEN {
        let s = if d.0 != 0 && d.1 != 0 { if i % 2 == 0 { (d.0, 0) } else { (0, d.1) } } else { d };
        let last = *path.last()?;
        match steps(grid, last).into_iter().find(|c| c.0 == last.0 + s.0 && c.2 == last.2 + s.1) {
            Some(n) => path.push(n),
            None => break,
        }
    }
    (path.len() >= 4).then_some(path)
}

/// Cost of leaving along `path`; `None` when it may not be taken at all.
fn cost(v: &View, path: &[Cell], d: (i32, i32)) -> Option<i32> {
    let end = *path.last()?;
    if is_dead_end(v.grid, end) {
        return None;
    }
    let (dl, mut total) = (f64::from(d.0).hypot(f64::from(d.1)), 0);
    for m in v.mobs {
        let (dx, dz) = (m.pos.x - v.feet.x, m.pos.z - v.feet.z);
        let dist = dx.hypot(dz).max(1e-9);
        let cos = (dx * f64::from(d.0) + dz * f64::from(d.1)) / (dist * dl);
        if m.kind() == MobKind::Creeper {
            let blast = path.iter().any(|c| cell_feet(*c).horiz_dist(m.pos) < BLAST);
            if blast && (m.swelling || dist < 9.0) {
                return None;
            }
            // any way that is not clearly away from it (90 degrees or more) costs a lot
            total += if cos > -0.3 { 100 } else { 0 };
        } else if dist < 6.0 && cos > 0.5 {
            total += 3;
        }
        if melee(m) && path.iter().skip(1).take(2).any(|c| cell_feet(*c).horiz_dist(m.pos) < 1.0) {
            total += 2;
        }
    }
    let fire: u32 = path.iter().skip(1).map(|c| seen_by(v, *c)).sum();
    Some(total + 2 * fire as i32)
}

/// The next tick of the breakout; `dir` remembers the chosen way between ticks.
pub fn step(v: &View, dir: &mut Option<usize>) -> Option<Decision> {
    let from = feet_cell(v.feet);
    let options: Vec<(usize, Vec<Cell>, i32)> =
        DIRS.iter().enumerate().filter_map(|(i, d)| line(v.grid, from, *d).and_then(|p| cost(v, &p, *d).map(|c| (i, p, c)))).collect();
    let best = options.iter().min_by_key(|o| o.2)?;
    let pick = dir.and_then(|k| options.iter().find(|o| o.0 == k)).filter(|o| o.2 <= best.2 + STICK).unwrap_or(best);
    *dir = Some(pick.0);
    let path = pick.1.clone();
    // one mob in the way: a sprinting swing throws it back, and the walk goes on in the same tick
    let blocker = v.mobs.iter().filter(|m| melee(m)).find(|m| path.iter().skip(1).take(2).any(|c| cell_feet(*c).horiz_dist(m.pos) < 1.0));
    if let Some(m) = blocker {
        if v.charged() && !v.bow.in_hand {
            if let Some(aim) = hit_point(v.grid, v.feet, m) {
                return Some(Decision::Strike { id: m.id(), aim, sprint: true, path });
            }
        }
    }
    Some(Decision::Move { path, face: None, sprint: true, why: Why::Flee })
}
