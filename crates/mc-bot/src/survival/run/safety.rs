//! Rules that keep the bot alive: what may be dug and where it may stand.

use super::ground::{falls, liquid, natural, passable};
use crate::nav::Cell;
use crate::world::{BlockPos, Face};

/// The loaded world as a lookup; `None` for unloaded blocks.
pub type View<'a> = dyn Fn(BlockPos) -> Option<&'static str> + 'a;

pub const SIDES: [Face; 6] = [Face::Down, Face::Up, Face::North, Face::South, Face::West, Face::East];

pub fn at(c: Cell) -> BlockPos {
    BlockPos::new(c.0, c.1, c.2)
}

/// Whether breaking `p` is safe: natural terrain, no liquid held back by it, nothing that
/// would fall into the hole, and every neighbour known.
pub fn safe_to_dig(view: &View, p: BlockPos) -> bool {
    let Some(name) = view(p) else { return false };
    if !natural(name) || passable(name) {
        return false;
    }
    SIDES.iter().all(|&s| view(p.offset(s)).is_some_and(|n| !liquid(n))) && !view(p.offset(Face::Up)).is_some_and(falls)
}

/// No lava beside the feet, the head or the floor of cell `c`, nor right above the head.
pub fn no_lava_near(view: &View, c: Cell) -> bool {
    let lava = |x, y, z| view(BlockPos::new(x, y, z)) == Some("lava");
    let beside = (-1..=1).any(|dx: i32| {
        (-1..=1).any(|dz: i32| (-1..=1).any(|dy| lava(c.0 + dx, c.1 + dy, c.2 + dz)))
    });
    !beside && !lava(c.0, c.1 + 2, c.2)
}
