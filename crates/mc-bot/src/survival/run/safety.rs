//! Rules that keep the bot alive: what may be dug and where it may stand.

use super::ctx::SCAFFOLD;
use super::ground::{falls, liquid, natural, passable};
use super::protect::{near_crafted, wild_tree, Rules};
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
pub fn safe_to_dig(view: &View, rules: &Rules, p: BlockPos) -> bool {
    safe_to_dig_with(view, rules, p, &|_| true)
}

/// [`safe_to_dig`] with the answer of `has_sign` for blocks of space (see `built_near_with`).
pub fn safe_to_dig_with(view: &View, rules: &Rules, p: BlockPos, has_sign: &dyn Fn((i32, i32, i32)) -> bool) -> bool {
    let Some(name) = view(p) else { return false };
    if passable(name) || rules.protected(p) {
        return false;
    }
    let own_scaffold = rules.own.contains(&p) && SCAFFOLD.contains(&name);
    if !own_scaffold && !natural(name) {
        return false;
    }
    let dry = SIDES.iter().all(|&s| view(p.offset(s)).is_some_and(|n| !liquid(n)));
    if !dry || view(p.offset(Face::Up)).is_some_and(falls) {
        return false;
    }
    let tree = || !name.ends_with("_log") || wild_tree(view, p);
    let own = |q: BlockPos| rules.own.contains(&q);
    own_scaffold
        || (rules.may_dig_in(p) && tree() && !near_crafted(view, rules, p) && super::structure::built_near_with(view, &own, p, has_sign).is_none())
}

/// A bed that stands alone (for the bed step only): exactly one other bed half beside it, no
/// crafted block and no sign of people within reach (both halves are left out of that check),
/// nothing protected and the digging allowed. Beds are crafted, so [`safe_to_dig`] never takes one.
pub fn lone_bed(view: &View, rules: &Rules, p: BlockPos, has_sign: &dyn Fn((i32, i32, i32)) -> bool) -> bool {
    let Some(name) = view(p) else { return false };
    if !name.ends_with("_bed") || rules.protected(p) || !rules.may_dig_in(p) {
        return false;
    }
    let halves: Vec<BlockPos> = SIDES.iter().map(|&s| p.offset(s)).filter(|q| view(*q).is_some_and(|n| n.ends_with("_bed"))).collect();
    let &[half] = halves.as_slice() else { return false };
    let masked = |q: BlockPos| if q == p || q == half { None } else { view(q) };
    let dry = SIDES.iter().all(|&s| view(p.offset(s)).is_some_and(|n| !liquid(n)));
    let no_own = |_: BlockPos| false;
    dry && !view(p.offset(Face::Up)).is_some_and(falls) && !near_crafted(&masked, rules, p) && super::structure::built_near_with(&masked, &no_own, p, has_sign).is_none()
}

/// No lava beside the feet, the head or the floor of cell `c`, nor right above the head.
pub fn no_lava_near(view: &View, c: Cell) -> bool {
    let lava = |x, y, z| view(BlockPos::new(x, y, z)) == Some("lava");
    let beside = (-1..=1).any(|dx: i32| {
        (-1..=1).any(|dz: i32| (-1..=1).any(|dy| lava(c.0 + dx, c.1 + dy, c.2 + dz)))
    });
    !beside && !lava(c.0, c.1 + 2, c.2)
}
