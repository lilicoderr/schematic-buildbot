//! Rules that keep the bot alive: what may be dug and where it may stand.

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
    dig_refusal(view, rules, p, has_sign).is_none()
}

/// Why breaking `p` is refused, by the rule's name (for the logs); `None` when it may be broken.
/// Owner's rules: the bot's own blocks are always diggable (only a protected area or the gather
/// area stops them); stone-like ground never protects (see `protect::stone_like`); with
/// `--allow-gather-anywhere` (`rules.anywhere`) others' blocks are diggable too.
pub fn dig_refusal(view: &View, rules: &Rules, p: BlockPos, has_sign: &dyn Fn((i32, i32, i32)) -> bool) -> Option<&'static str> {
    let Some(name) = view(p) else { return Some("the block is not loaded") };
    if passable(name) {
        return Some("nothing to dig");
    }
    if rules.protected(p) {
        return Some("a protected area (--protect)");
    }
    if !rules.may_dig_in(p) {
        return Some("outside the gather area");
    }
    let dry = SIDES.iter().all(|&s| view(p.offset(s)).is_some_and(|n| !liquid(n)));
    if !dry {
        return Some("liquid beside the block");
    }
    if view(p.offset(Face::Up)).is_some_and(falls) {
        return Some("a falling block above");
    }
    if rules.own.contains(&p) {
        return None;
    }
    if rules.anywhere {
        return None;
    }
    if !natural(name) {
        return Some("not natural ground (somebody's block)");
    }
    if name.ends_with("_log") && !wild_tree(view, p) {
        return Some("a log of a built tree");
    }
    if near_crafted(view, rules, p) {
        return Some("a crafted block of somebody's beside it");
    }
    let own = |q: BlockPos| rules.own.contains(&q);
    super::structure::built_near_with(view, &own, p, has_sign)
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
