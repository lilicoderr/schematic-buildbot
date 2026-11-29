//! Routes scored by how many archers can shoot along them: running across their lines of fire
//! is how a bot gets an arrow in the back.

use super::deadend::is_dead_end;
use super::escape::{dark, passable};
use super::field::Flood;
use super::mobs::{MobKind, BOW_RANGE};
use super::sight::mob_sees;
use super::view::View;
use crate::nav::{cell_feet, feet_cell, Cell};
use std::collections::HashMap;

/// Archers that see a cell within bow range.
pub fn seen_by(v: &View, c: Cell) -> u32 {
    let feet = cell_feet(c);
    v.mobs.iter().filter(|m| m.kind() == MobKind::Skeleton && feet.dist(m.pos) < BOW_RANGE + 3.0 && mob_sees(v.grid, m, feet)).count() as u32
}

/// Total exposure of a walk, one unit per archer per step, the last cell counting extra since
/// the bot stays there.
pub fn route_cost(path: &[Cell], seen: &HashMap<Cell, u32>) -> u32 {
    let walk: u32 = path.iter().skip(1).map(|c| seen.get(c).copied().unwrap_or(0)).sum();
    walk + 4 * path.last().and_then(|c| seen.get(c)).copied().unwrap_or(0)
}

/// The least exposed route of up to `steps` steps (staying put excluded), with the number of
/// archers still seeing its end. `None` when nowhere can be walked to.
pub fn quiet_route(v: &View, steps: u32) -> Option<(Vec<Cell>, u32)> {
    let from = feet_cell(v.feet);
    let flood = Flood::run(v.grid, from, steps, &|c| passable(from, c, v.mobs) && !dark(v.grid, from, c));
    let seen: HashMap<Cell, u32> = flood.order.iter().map(|c| (*c, seen_by(v, *c))).collect();
    let mut scored: Vec<(u32, Cell)> =
        flood.order.iter().copied().filter(|c| *c != from).map(|c| (route_cost(&flood.path(c), &seen) * 4 + flood.dist(c).unwrap_or(0), c)).collect();
    scored.sort_by_key(|p| p.0);
    // the dead-end check is costly: only the best few are asked
    let end = scored.iter().take(10).map(|p| p.1).find(|c| !is_dead_end(v.grid, *c))?;
    Some((flood.path(end), seen[&end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_across_the_fire_costs_more_than_one_out_of_it() {
        let seen: HashMap<Cell, u32> = [((0, 64, 0), 3), ((1, 64, 0), 3), ((2, 64, 0), 3), ((0, 64, 1), 0), ((0, 64, 2), 0)].into();
        let across = [(0, 64, 0), (1, 64, 0), (2, 64, 0)];
        let away = [(0, 64, 0), (0, 64, 1), (0, 64, 2)];
        assert!(route_cost(&across, &seen) > route_cost(&away, &seen));
        assert_eq!(route_cost(&away, &seen), 0);
    }
}
