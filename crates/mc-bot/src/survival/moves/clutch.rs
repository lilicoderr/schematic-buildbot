//! Clutches: landing safely from a fall. Water bucket (not in the Nether, where water
//! evaporates), a block under the feet against any face in reach (also the side of the bot's own
//! bridge), and picking the water up again afterwards.
use super::phys::{click_point, Rig};
use crate::survival::combat::grid::{Grid, Kind};
use crate::world::{BlockPos, Face, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dim { Overworld, Nether, End }

#[derive(Debug, Clone, Copy, Default)]
pub struct Kit {
    pub blocks: i32,
    pub water: bool,
    /// Hay bale, slime block, boat ...: any soft landing carried.
    pub soft: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Clutch {
    None,
    /// Place a block against `support`'s `face`.
    Block { support: BlockPos, face: Face },
    /// Use the water bucket, looking at `aim` (the top of the ground block `ground`).
    Water { aim: Vec3, ground: BlockPos },
    /// Pick the water back up (the bot stands in it, looking down).
    PickUp { at: BlockPos },
}

/// Falls shorter than this are survived without a clutch (3 blocks of free fall).
pub const MIN_FALL: f64 = 4.0;
/// How far above the ground the water bucket's ray reaches (4.5 from the eye).
pub const WATER_WINDOW: f64 = 4.4 - super::phys::EYE;

/// The top of the first solid block below the column of `feet`.
pub fn ground_below(grid: &dyn Grid, feet: Vec3) -> Option<i32> {
    let (x, z) = (feet.x.floor() as i32, feet.z.floor() as i32);
    let from = (feet.y - 1e-6).floor() as i32;
    (from - 400..=from).rev().find(|y| grid.kind(BlockPos::new(x, *y, z)).is_solid()).map(|y| y + 1)
}

/// Whether some tick of the fall from here lands the bot inside the water window above the
/// ground (at 3.9 blocks per tick the window can be skipped between two ticks).
pub fn can_save_with_water(grid: &dyn Grid, rig: &Rig) -> bool {
    let Some(top) = ground_below(grid, rig.body.feet) else { return false };
    let (mut y, mut vy) = (rig.body.feet.y, rig.body.vel.y);
    while y > f64::from(top) {
        if y - f64::from(top) <= WATER_WINDOW {
            return true;
        }
        y += vy;
        vy = (vy - 0.08) * 0.98;
    }
    false
}

/// The block under the feet: the cell below the body, against the first neighbour whose face is in
/// reach and in sight. `None` when nothing is in reach (a long fall, nothing beside the bot).
pub fn block_clutch(grid: &dyn Grid, rig: &Rig, blocks: i32) -> Option<(BlockPos, Face)> {
    let f = rig.body.feet;
    if blocks <= 0 || rig.body.on_ground {
        return None;
    }
    let t = BlockPos::new(f.x.floor() as i32, f.y.ceil() as i32 - 1, f.z.floor() as i32);
    if grid.kind(t).is_solid() {
        return None;
    }
    [Face::Down, Face::North, Face::South, Face::West, Face::East, Face::Up].into_iter().find_map(|side| {
        let support = t.offset(side);
        grid.kind(support).is_solid().then_some(())?;
        click_point(grid, rig.eye(), f, support, side.opposite())?;
        Some((support, side.opposite()))
    })
}

/// What to do this tick of a fall that began at height `fell_from`.
pub fn decide(grid: &dyn Grid, rig: &Rig, dim: Dim, kit: Kit, fell_from: f64) -> Clutch {
    let f = rig.body.feet;
    if rig.body.on_ground {
        let at = BlockPos::new(f.x.floor() as i32, f.y.floor() as i32, f.z.floor() as i32);
        return if kit.water && grid.kind(at) == Kind::Water { Clutch::PickUp { at } } else { Clutch::None };
    }
    let Some(top) = ground_below(grid, f) else {
        return block_clutch(grid, rig, kit.blocks).map_or(Clutch::None, |(support, face)| Clutch::Block { support, face });
    };
    let long = fell_from - f.y + (f.y - f64::from(top)) > MIN_FALL && rig.body.vel.y < -0.3;
    let ground = BlockPos::new(f.x.floor() as i32, top - 1, f.z.floor() as i32);
    if long && kit.water && dim == Dim::Overworld && grid.kind(ground) != Kind::Water && grid.kind(BlockPos::new(ground.x, top, ground.z)) != Kind::Water && f.y - f64::from(top) <= WATER_WINDOW {
        let aim = Vec3::new(f.x.floor() + 0.5, f64::from(top), f.z.floor() + 0.5);
        return Clutch::Water { aim, ground };
    }
    // the nether (or no bucket): a block, while there is something to place it against
    block_clutch(grid, rig, kit.blocks).map_or(Clutch::None, |(support, face)| Clutch::Block { support, face })
}

/// Knocked off the bridge sideways or back: build a chain of blocks at the level of the bridge
/// under the columns the flight will cross, outward from the bridge, one per tick, each against
/// the one before (a flight carries about a block a tick, a chain grows a block a tick).
pub fn catch(grid: &dyn Grid, rig: &Rig, blocks: i32, level: i32) -> Option<(BlockPos, Face)> {
    if blocks <= 0 {
        return None;
    }
    let mut r = *rig;
    r.sneak = false;
    let mut cols: Vec<(i32, i32)> = Vec::new();
    for _ in 0..16 {
        let f = r.body.feet;
        if f.y < f64::from(level) + 1.0 - 0.3 {
            break;
        }
        let c = (f.x.floor() as i32, f.z.floor() as i32);
        if cols.last() != Some(&c) {
            cols.push(c);
        }
        r.step(grid, (0.0, 0.0), false);
    }
    let f = rig.body.feet;
    cols.into_iter().find_map(|(x, z)| {
        let t = BlockPos::new(x, level, z);
        if grid.kind(t).is_solid() {
            return None;
        }
        [Face::North, Face::South, Face::West, Face::East, Face::Down].into_iter().find_map(|side| {
            let support = t.offset(side);
            grid.kind(support).is_solid().then_some(())?;
            click_point(grid, rig.eye(), f, support, side.opposite())?;
            Some((support, side.opposite()))
        })
    })
}
