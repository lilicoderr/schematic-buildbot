//! Escape routes: a way from a cell to somewhere clearly farther from every mob, that does not
//! pass next to a mob, does not end in a pocket and does not lead into the dark.

use super::deadend::is_dead_end;
use super::field::{ledge, near_drop, roofed, Flood};
use super::grid::Grid;
use super::mobs::{Hostile, MobKind};
use super::sight::mob_sees;
use crate::nav::{cell_feet, Cell};

/// How far an escape route must lead, in steps and in straight distance from its start.
pub const ESCAPE_STEPS: u32 = 10;
pub const ESCAPE_SPAN: f64 = 8.0;
const SEARCH: u32 = 24;
const SEEN_PENALTY: f64 = 4.0;

/// How close a route may pass by a mob.
pub fn berth(kind: MobKind) -> f64 {
    match kind {
        MobKind::Creeper => 3.6,
        MobKind::Spider => 2.6,
        MobKind::Zombie => 2.2,
        MobKind::Skeleton => 2.2,
    }
}

pub fn mob_distance(c: Cell, mob: &Hostile) -> f64 {
    let f = cell_feet(c);
    if (f.y - mob.pos.y).abs() > 3.0 {
        return 16.0;
    }
    f.horiz_dist(mob.pos)
}

/// Distance from `c` to the nearest mob.
pub fn nearest(c: Cell, mobs: &[Hostile]) -> f64 {
    mobs.iter().map(|m| mob_distance(c, m)).fold(f64::MAX, f64::min)
}

/// Whether a route starting at `from` may enter `c`: outside every berth, or, when the start
/// is already inside one, not closer to that mob than the start is.
pub fn passable(from: Cell, c: Cell, mobs: &[Hostile]) -> bool {
    mobs.iter().all(|m| {
        let d = mob_distance(c, m);
        d >= berth(m.kind()) || (d > mob_distance(from, m) - 0.05 && d > 1.2)
    })
}

/// A retreat may not go under a roof (a cave) when it starts under the open sky.
pub fn dark(grid: &dyn Grid, from: Cell, c: Cell) -> bool {
    roofed(grid, c) && !roofed(grid, from)
}

/// The route to safety from `from`, if there is one.
pub fn escape_path(grid: &dyn Grid, from: Cell, mobs: &[Hostile]) -> Option<Vec<Cell>> {
    let flood = Flood::run(grid, from, SEARCH, &|c| passable(from, c, mobs) && !dark(grid, from, c));
    let origin = cell_feet(from);
    let now = nearest(from, mobs);
    let goal = flood.order.iter().copied().filter(|&c| {
        flood.dist(c).is_some_and(|d| d >= ESCAPE_STEPS)
            && cell_feet(c).horiz_dist(origin) >= ESCAPE_SPAN
            && nearest(c, mobs) >= (now + 3.0).min(8.0)
            && !ledge(grid, c)
    });
    goal.take(12).find(|&c| !is_dead_end(grid, c)).map(|c| flood.path(c))
}

/// A route that gains the most distance from the mobs, up to `max_steps`, ending somewhere with
/// onward exits and a further escape.
pub fn retreat_path(grid: &dyn Grid, from: Cell, mobs: &[Hostile], max_steps: u32) -> Option<Vec<Cell>> {
    let flood = Flood::run(grid, from, max_steps, &|c| passable(from, c, mobs) && !dark(grid, from, c));
    let score = |c: Cell| {
        let open = super::field::steps(grid, c).len() as f64;
        nearest(c, mobs).min(16.0) + 0.4 * open - 0.15 * f64::from(flood.dist(c).unwrap_or(0))
    };
    let mut cells: Vec<(f64, Cell)> = flood.order.iter().copied().filter(|&c| c != from && !near_drop(grid, c)).map(|c| (score(c), c)).collect();
    cells.sort_by(|a, b| b.0.total_cmp(&a.0));
    // among the best, a place the archers cannot see beats a few more blocks of distance
    cells.truncate(40);
    for cell in &mut cells {
        let feet = cell_feet(cell.1);
        let seen = mobs.iter().filter(|m| m.kind() == MobKind::Skeleton && mob_sees(grid, m, feet)).count();
        cell.0 -= SEEN_PENALTY * seen as f64;
    }
    cells.sort_by(|a, b| b.0.total_cmp(&a.0));
    cells
        .into_iter()
        .take(12)
        .map(|c| c.1)
        .find(|&c| !is_dead_end(grid, c) && escape_path(grid, c, mobs).is_some())
        .map(|c| flood.path(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::{Kind, TestGrid};
    use crate::world::Vec3;

    fn zombie(x: i32, z: i32) -> Hostile {
        Hostile::new(x * 100 + z, 124, Vec3::new(f64::from(x) + 0.5, 64.0, f64::from(z) + 0.5)).unwrap()
    }

    #[test]
    fn a_retreat_never_picks_the_dead_end() {
        // a closed alley runs east from the bot, open ground lies north and west
        let mut g = TestGrid::flat(64);
        g.fill((2, 64, -2), (16, 66, -2), Kind::Solid);
        g.fill((2, 64, 2), (16, 66, 2), Kind::Solid);
        g.fill((16, 64, -2), (16, 66, 2), Kind::Solid);
        let mobs = [zombie(-5, 0)];
        let path = retreat_path(&g, (1, 64, 0), &mobs, 14).unwrap();
        for c in &path {
            assert!(!(c.0 >= 4 && c.0 < 16 && c.2.abs() < 2), "entered the alley at {c:?}: {path:?}");
        }
        assert!(!is_dead_end(&g, *path.last().unwrap()));
    }

    #[test]
    fn a_mob_in_the_only_mouth_means_no_escape() {
        let mut g = TestGrid::flat(64);
        g.fill((-1, 64, -1), (12, 66, 1), Kind::Solid);
        g.fill((0, 64, 0), (12, 66, 0), Kind::Air);
        assert!(escape_path(&g, (1, 64, 0), &[zombie(8, 0)]).is_none());
        assert!(escape_path(&g, (1, 64, 0), &[]).is_some_and(|p| p.len() > 10));
    }

    #[test]
    fn lava_water_and_cliffs_are_not_escapes() {
        let mut g = TestGrid::flat(64);
        // an island: lava to the north, water to the south, a deep drop east, a mob west
        g.fill((-30, 63, 3), (30, 63, 30), Kind::Hazard);
        g.fill((-30, 63, -30), (30, 63, -3), Kind::Water);
        g.fill((5, 40, -2), (30, 63, 2), Kind::Air);
        assert!(escape_path(&g, (0, 64, 0), &[zombie(-7, 0)]).is_none());
    }
}
