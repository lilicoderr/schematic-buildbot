//! Finding a Nether fortress and getting to it alive (roadmap stage 3a). Pure: the seed lookup
//! (a user-provided seed only), the search sweep along an axis, brick detection and the safety
//! rules for the walk (lava bridges, lava edges, soul sand, ghasts). **Not live-tested.**

use super::policy::{self, Ghast, Structure};
use super::world::View;
use crate::world::BlockPos;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub x: i32,
    pub z: i32,
    pub distance: i32,
}

/// Fortress positions (Nether coordinates, nearest first) for a seed the user gave. Empty for
/// an unknown version or when the finder cannot be built.
pub fn from_seed(version: &str, seed: i64, from: (i32, i32), radius: i32, count: usize) -> Vec<Target> {
    use mc_seed::{Dimension, Structure as S, Version, World};
    let Some(version) = Version::parse(version) else { return Vec::new() };
    let Some(mut world) = World::new(version, Dimension::Nether, seed) else { return Vec::new() };
    world.nearest_structures(S::Fortress, from, radius, count).into_iter().map(|h| Target { x: h.x, z: h.z, distance: h.distance }).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Z,
}

/// Fortresses lie in strips: sweep along the axis the bot already stands closer to.
pub fn pick_axis(from: (i32, i32)) -> Axis {
    if from.1.abs() <= from.0.abs() { Axis::X } else { Axis::Z }
}

/// Search points along `axis` through `from`: here, then `step` out on each side, alternating,
/// so the nearer ground is always searched first.
pub fn sweep(from: (i32, i32), axis: Axis, step: i32, n: usize) -> Vec<(i32, i32)> {
    (0..n as i32)
        .map(|i| {
            let k = (i + 1) / 2 * if i % 2 == 1 { 1 } else { -1 };
            match axis {
                Axis::X => (from.0 + k * step, from.1),
                Axis::Z => (from.0, from.1 + k * step),
            }
        })
        .collect()
}

fn is_fortress_block(name: &str) -> bool {
    matches!(name, "nether_bricks" | "nether_brick_fence" | "nether_brick_stairs" | "nether_brick_slab" | "nether_brick_wall")
}

/// Nether bricks in the loaded blocks within `r` of `c` (every second block is sampled).
pub fn count_bricks(v: &dyn View, c: BlockPos, r: i32) -> u32 {
    let mut n = 0;
    for dx in (-r..=r).step_by(2) {
        for dy in (-r..=r).step_by(2) {
            for dz in (-r..=r).step_by(2) {
                n += u32::from(v.block(BlockPos::new(c.x + dx, c.y + dy, c.z + dz)).is_some_and(is_fortress_block));
            }
        }
    }
    n
}

/// Whether the bricks seen mean a fortress (a few stray bricks of a bastion do not).
pub fn fortress_in_sight(v: &dyn View, c: BlockPos, r: i32) -> bool {
    // sampling every second block sees about an eighth of the bricks
    policy::structure(count_bricks(v, c, r) * 8, 0, 0) == Some(Structure::Fortress)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floor {
    Solid,
    SoulSand,
    Lava,
    Air,
    Unknown,
}

/// One cell of the planned walk: the floor under it and what flanks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub floor: Floor,
    pub lava_beside: bool,
    /// A solid wall on the lava side (nothing to slide off into).
    pub wall_beside: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Walk,
    /// Place a block on the floor cell first (lava or a gap under it).
    Bridge,
    /// Walk, but put a block on the lava side first: no walking a lava edge without a wall.
    Rail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leg {
    Go { steps: Vec<Step>, blocks: u32 },
    /// Not enough blocks, soul sand beside lava, or unknown ground.
    Refuse(usize),
}

pub fn plan_leg(cells: &[Cell], blocks: u32) -> Leg {
    let (mut steps, mut used) = (Vec::new(), 0);
    for (i, c) in cells.iter().enumerate() {
        let (step, cost) = match c.floor {
            Floor::Unknown => return Leg::Refuse(i),
            Floor::SoulSand if c.lava_beside => return Leg::Refuse(i),
            Floor::Lava | Floor::Air => (Step::Bridge, 1 + u32::from(c.lava_beside && !c.wall_beside)),
            _ if c.lava_beside && !c.wall_beside => (Step::Rail, 1),
            _ => (Step::Walk, 0),
        };
        used += cost;
        if used > blocks {
            return Leg::Refuse(i);
        }
        steps.push(step);
    }
    Leg::Go { steps, blocks: used }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Continue,
    /// Put a block between the ghast and the bot, then go on.
    Cover,
    Hold,
    Retreat,
}

/// What to do about a ghast while crossing: a bridge has no wall, so cover is a placed block.
pub fn ghast_reply(g: Ghast, on_bridge: bool) -> Reply {
    match (g, on_bridge) {
        (Ghast::Ignore, _) => Reply::Continue,
        (Ghast::Retreat, _) => Reply::Retreat,
        (Ghast::Cover, true) => Reply::Cover,
        (Ghast::Cover, false) => Reply::Hold,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::nether::world::synth::Synth;

    const SOLID: Cell = Cell { floor: Floor::Solid, lava_beside: false, wall_beside: false };

    #[test]
    fn an_unknown_version_or_seed_gives_no_targets() {
        assert!(from_seed("1.7", 1, (0, 0), 1000, 3).is_empty());
        let near = from_seed("1.21.1", 12345, (0, 0), 2000, 3);
        assert!(near.windows(2).all(|w| w[0].distance <= w[1].distance));
        assert!(near.len() <= 3);
    }

    #[test]
    fn the_sweep_alternates_around_the_start() {
        let s = sweep((100, 50), Axis::X, 200, 5);
        assert_eq!(s, vec![(100, 50), (300, 50), (-100, 50), (500, 50), (-300, 50)]);
        assert_eq!(sweep((0, 0), Axis::Z, 10, 2), vec![(0, 0), (0, 10)]);
        assert_eq!(pick_axis((500, 20)), Axis::X);
        assert_eq!(pick_axis((20, -500)), Axis::Z);
    }

    #[test]
    fn bricks_make_a_fortress_only_in_numbers() {
        let mut w = Synth::flat("netherrack");
        let c = BlockPos::new(0, 70, 0);
        assert!(!fortress_in_sight(&w, c, 8));
        w.fill((0, 1), (64, 64), (0, 1), "nether_bricks");
        assert!(!fortress_in_sight(&w, c, 8));
        w.fill((-8, 8), (64, 66), (-8, 8), "nether_bricks");
        assert!(fortress_in_sight(&w, c, 8));
    }

    #[test]
    fn lava_is_bridged_and_lava_edges_get_a_rail() {
        let lava = Cell { floor: Floor::Lava, ..SOLID };
        let edge = Cell { lava_beside: true, ..SOLID };
        let walled = Cell { lava_beside: true, wall_beside: true, ..SOLID };
        let Leg::Go { steps, blocks } = plan_leg(&[SOLID, edge, walled, lava, lava], 10) else { panic!() };
        assert_eq!(steps, vec![Step::Walk, Step::Rail, Step::Walk, Step::Bridge, Step::Bridge]);
        assert_eq!(blocks, 3);
    }

    #[test]
    fn a_leg_is_refused_without_blocks_or_over_soul_sand_by_lava() {
        let lava = Cell { floor: Floor::Lava, ..SOLID };
        assert_eq!(plan_leg(&[lava, lava, lava], 2), Leg::Refuse(2));
        let sand = Cell { floor: Floor::SoulSand, lava_beside: true, wall_beside: true, ..SOLID };
        assert_eq!(plan_leg(&[SOLID, sand], 9), Leg::Refuse(1));
        let dry_sand = Cell { floor: Floor::SoulSand, ..SOLID };
        assert!(matches!(plan_leg(&[dry_sand], 0), Leg::Go { .. }));
        assert_eq!(plan_leg(&[Cell { floor: Floor::Unknown, ..SOLID }], 9), Leg::Refuse(0));
    }

    #[test]
    fn ghasts_on_a_bridge_get_a_block_in_the_way() {
        assert_eq!(ghast_reply(Ghast::Cover, true), Reply::Cover);
        assert_eq!(ghast_reply(Ghast::Cover, false), Reply::Hold);
        assert_eq!(ghast_reply(Ghast::Retreat, true), Reply::Retreat);
        assert_eq!(ghast_reply(Ghast::Ignore, true), Reply::Continue);
    }
}
