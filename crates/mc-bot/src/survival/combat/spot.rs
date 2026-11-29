//! Where to stand and fight: back or sides against a wall, in a door frame or gap, but never
//! without a way out. Creepers reverse the wish for a wall behind.

use super::deadend::is_dead_end;
use super::escape::{dark, escape_path, passable};
use super::field::{at, near_build, near_drop, Flood};
use super::grid::{Grid, Kind};
use super::mobs::{Hostile, MobKind};
use super::sight::mob_sees;
use crate::nav::{cell_feet, Cell};

fn wall(grid: &dyn Grid, c: Cell, d: (i32, i32)) -> bool {
    let n = (c.0 + d.0, c.1, c.2 + d.1);
    // unloaded blocks are not a wall to lean on
    (0..2).all(|dy| matches!(at(grid, n, dy), Kind::Solid | Kind::Build))
}

/// The dominant cardinal direction from `c` to the middle of the mobs.
pub fn threat_dir(c: Cell, mobs: &[Hostile]) -> (i32, i32) {
    let f = cell_feet(c);
    let n = mobs.len().max(1) as f64;
    let dx = mobs.iter().map(|m| m.pos.x - f.x).sum::<f64>() / n;
    let dz = mobs.iter().map(|m| m.pos.z - f.z).sum::<f64>() / n;
    if dx.abs() >= dz.abs() {
        (if dx >= 0.0 { 1 } else { -1 }, 0)
    } else {
        (0, if dz >= 0.0 { 1 } else { -1 })
    }
}

/// (wall behind, number of walls at the sides) relative to the threat.
pub fn cover(grid: &dyn Grid, c: Cell, mobs: &[Hostile]) -> (bool, u32) {
    let (tx, tz) = threat_dir(c, mobs);
    let sides = [(tz, tx), (-tz, -tx)];
    (wall(grid, c, (-tx, -tz)), sides.iter().filter(|s| wall(grid, c, **s)).count() as u32)
}

/// A wall right behind the cell, seen from any one creeper (not from the middle of the crowd).
pub fn backed(grid: &dyn Grid, c: Cell, mobs: &[Hostile]) -> bool {
    mobs.iter().filter(|m| m.kind() == MobKind::Creeper).any(|m| cover(grid, c, std::slice::from_ref(m)).0)
}

/// A place no creeper may catch the bot in: against a wall or beside somebody's build.
pub fn creeper_trap(grid: &dyn Grid, c: Cell, mobs: &[Hostile]) -> bool {
    mobs.iter().any(|m| m.kind() == MobKind::Creeper) && (backed(grid, c, mobs) || near_build(grid, c, 4))
}

fn score(grid: &dyn Grid, c: Cell, mobs: &[Hostile], walk: u32) -> f64 {
    let (back, sides) = cover(grid, c, mobs);
    let creeper = mobs.iter().any(|m| m.kind() == MobKind::Creeper);
    let archers = mobs.iter().filter(|m| m.kind() == MobKind::Skeleton && mob_sees(grid, m, cell_feet(c))).count();
    let walls = if creeper {
        // room to back away matters more than cover
        if back { -20.0 } else { -2.0 * f64::from(sides) }
    } else {
        6.0 * f64::from(u8::from(back)) + 4.0 * f64::from(sides)
    };
    // expose the bot to one archer at a time
    let exposure = 9.0 * archers.saturating_sub(1) as f64;
    walls - exposure - 0.6 * f64::from(walk)
}

/// Whether the bot may make a stand at `c`.
pub fn allowed(grid: &dyn Grid, from: Cell, c: Cell, mobs: &[Hostile]) -> bool {
    if near_drop(grid, c) || dark(grid, from, c) {
        return false;
    }
    if creeper_trap(grid, c, mobs) {
        return false;
    }
    !is_dead_end(grid, c) && escape_path(grid, c, mobs).is_some()
}

/// The best fighting position within `max_steps`, as the route to it.
pub fn choose(grid: &dyn Grid, from: Cell, mobs: &[Hostile], max_steps: u32) -> Option<Vec<Cell>> {
    let flood = Flood::run(grid, from, max_steps, &|c| passable(from, c, mobs));
    let mut ranked: Vec<(f64, Cell)> = flood.order.iter().map(|&c| (score(grid, c, mobs, flood.dist(c).unwrap_or(0)), c)).collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked.into_iter().take(40).find(|(_, c)| allowed(grid, from, *c, mobs)).map(|(_, c)| flood.path(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::TestGrid;
    use crate::world::Vec3;

    fn mob(type_id: i32, x: f64, z: f64) -> Hostile {
        Hostile::new((x * 10.0 + z) as i32, type_id, Vec3::new(x, 64.0, z)).unwrap()
    }

    fn walled() -> TestGrid {
        let mut g = TestGrid::flat(64);
        g.fill((-4, 64, -3), (-4, 66, 3), Kind::Solid);
        g
    }

    #[test]
    fn zombies_are_fought_with_the_back_to_a_wall() {
        let g = walled();
        let mobs = [mob(124, 9.5, 0.5), mob(124, 9.5, 2.5)];
        let path = choose(&g, (0, 64, 0), &mobs, 10).unwrap();
        let spot = *path.last().unwrap();
        assert!(cover(&g, spot, &mobs).0, "{spot:?}");
        assert!(escape_path(&g, spot, &mobs).is_some());
    }

    #[test]
    fn a_creeper_is_never_fought_with_the_back_to_a_wall() {
        let g = walled();
        let mobs = [mob(23, 9.5, 0.5)];
        for start in [(0, 64, 0), (-3, 64, 0)] {
            let path = choose(&g, start, &mobs, 10).unwrap();
            assert!(!backed(&g, *path.last().unwrap(), &mobs));
        }
    }

    #[test]
    fn zombies_on_the_far_side_do_not_hide_a_wall_behind_a_creeper_fight() {
        let g = walled();
        let creeper = mob(23, 9.5, 0.5);
        let mobs = [creeper.clone(), mob(124, -20.5, 0.5), mob(124, -20.5, 2.5)];
        assert!(backed(&g, (-3, 64, 0), &mobs));
        assert!(!allowed(&g, (0, 64, 0), (-3, 64, 0), &mobs));
    }

    #[test]
    fn creeper_fights_keep_away_from_builds() {
        let mut g = TestGrid::flat(64);
        g.fill((-2, 64, -2), (2, 65, 2), Kind::Build);
        let mobs = [mob(23, 12.5, 0.5)];
        let path = choose(&g, (3, 64, 0), &mobs, 14).unwrap();
        assert!(!near_build(&g, *path.last().unwrap(), 4));
    }

    #[test]
    fn a_gap_with_an_exit_behind_beats_open_ground_and_a_closed_one_is_refused() {
        // a doorway in a long wall: room to retreat behind it
        let mut g = TestGrid::flat(64);
        g.fill((3, 64, -8), (3, 66, 8), Kind::Solid);
        g.fill((3, 64, 0), (3, 65, 0), Kind::Air);
        let mobs = [mob(124, 9.5, 0.5)];
        let spot = *choose(&g, (0, 64, 0), &mobs, 8).unwrap().last().unwrap();
        assert!(cover(&g, spot, &mobs).1 == 2 || cover(&g, spot, &mobs).0, "{spot:?}");
        // the end of a closed 1-wide alley is never chosen
        let mut g = TestGrid::flat(64);
        g.fill((-6, 64, -1), (2, 66, 1), Kind::Solid);
        g.fill((-5, 64, 0), (2, 66, 0), Kind::Air);
        let spot = *choose(&g, (3, 64, 0), &mobs, 12).unwrap().last().unwrap();
        assert!(!(spot.2 == 0 && (-5..=1).contains(&spot.0)), "{spot:?}");
    }
}
