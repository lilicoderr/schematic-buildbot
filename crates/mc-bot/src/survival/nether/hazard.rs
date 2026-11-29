//! Where the bot may stand and what it may dig. Everything unknown counts as dangerous.

use super::world::{is_fluid, is_gravity, open, View};
use crate::nav::{is_standable_surface, Cell};
use crate::world::{BlockPos, Face};

/// Deepest ground below a neighbouring column that is not a ledge (feet fall at most 3).
const LEDGE_SCAN: i32 = 4;
pub const ALL_FACES: [Face; 6] = [Face::Down, Face::Up, Face::North, Face::South, Face::West, Face::East];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsafe {
    Unloaded,
    NoFloor,
    Blocked,
    Lava,
    /// A neighbouring column drops further than the bot survives unhurt, or into a fluid.
    Ledge,
    /// The floor is sand or gravel with nothing solid under it.
    LooseFloor,
}

pub fn pos(c: Cell) -> BlockPos {
    BlockPos::new(c.0, c.1, c.2)
}

pub fn at(p: BlockPos, dx: i32, dy: i32, dz: i32) -> BlockPos {
    BlockPos::new(p.x + dx, p.y + dy, p.z + dz)
}

/// A full block that carries the player without hurting.
pub fn good_floor(v: &dyn View, p: BlockPos) -> bool {
    v.block(p).is_some_and(|n| {
        let hurts = matches!(n, "magma_block" | "cactus" | "campfire" | "soul_campfire" | "cobweb" | "powder_snow");
        !hurts && !is_fluid(n) && !n.ends_with("fire") && !super::world::is_open_name(n) && is_standable_surface(n, None)
    })
}

/// No lava (and nothing unknown) within one block sideways, from the floor to above the head.
fn lava_clear(v: &dyn View, feet: BlockPos) -> Result<(), Unsafe> {
    for dx in -1..=1 {
        for dz in -1..=1 {
            for dy in -1..=2 {
                match v.block(at(feet, dx, dy, dz)) {
                    None => return Err(Unsafe::Unloaded),
                    Some("lava") => return Err(Unsafe::Lava),
                    Some(_) => {}
                }
            }
        }
    }
    Ok(())
}

/// Stepping off in `side` would drop too far, or into a fluid or fire.
fn is_ledge(v: &dyn View, feet: BlockPos, side: Face) -> bool {
    let n = feet.offset(side);
    if !open(v, n) {
        return false;
    }
    for d in 1..=LEDGE_SCAN {
        let below = at(n, 0, -d, 0);
        if good_floor(v, below) {
            return false;
        }
        if !open(v, below) {
            return true;
        }
    }
    true
}

/// May a standing (not sneaking) bot have its feet in `c`?
pub fn check_stand(v: &dyn View, c: Cell) -> Result<(), Unsafe> {
    let feet = pos(c);
    lava_clear(v, feet)?;
    if !open(v, feet) || !open(v, at(feet, 0, 1, 0)) {
        return Err(Unsafe::Blocked);
    }
    if !good_floor(v, feet.below()) {
        return Err(Unsafe::NoFloor);
    }
    let loose = v.block(feet.below()).is_some_and(is_gravity);
    if loose && !good_floor(v, at(feet, 0, -2, 0)) {
        return Err(Unsafe::LooseFloor);
    }
    if Face::HORIZONTAL.iter().any(|&s| is_ledge(v, feet, s)) {
        return Err(Unsafe::Ledge);
    }
    Ok(())
}

pub fn safe_stand(v: &dyn View, c: Cell) -> bool {
    check_stand(v, c).is_ok()
}

/// Breaking `p` must not release a fluid or drop sand or gravel.
pub fn safe_to_dig(v: &dyn View, p: BlockPos) -> bool {
    let no_fluid = ALL_FACES.iter().all(|&f| v.block(p.offset(f)).is_some_and(|n| !is_fluid(n)));
    no_fluid && !v.block(p.offset(Face::Up)).is_some_and(is_gravity)
}

/// Obsidian that can be mined and kept: no fluid touches it and its drop lands on solid ground.
pub fn safe_obsidian(v: &dyn View, p: BlockPos) -> bool {
    v.block(p) == Some("obsidian") && safe_to_dig(v, p) && good_floor(v, p.below())
}
