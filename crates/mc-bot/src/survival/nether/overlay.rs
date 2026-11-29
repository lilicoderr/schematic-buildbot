//! A world being planned: the real view plus the planner's own changes.

use super::hazard::{safe_stand, ALL_FACES};
use super::lava::{eye, face_aim};
use super::route::route;
use super::world::{open, solid, View};
use crate::nav::{cell_feet, Cell};
use crate::survival::act::terrain::visible_face;
use crate::world::{eye_to_box, BlockPos, Face};
use std::collections::HashMap;

pub struct Overlay<'a> {
    base: &'a dyn View,
    edits: HashMap<BlockPos, &'static str>,
}

impl<'a> Overlay<'a> {
    pub fn new(base: &'a dyn View) -> Self {
        Overlay { base, edits: HashMap::new() }
    }

    pub fn set(&mut self, p: BlockPos, name: &'static str) {
        self.edits.insert(p, name);
    }
}

impl View for Overlay<'_> {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        self.edits.get(&p).copied().or_else(|| self.base.block(p))
    }

    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        match self.edits.get(&p) {
            Some(&n) => matches!(n, "water" | "lava").then_some(0),
            None => self.base.fluid_level(p),
        }
    }
}

/// The body of a player standing in `c` overlaps the block cell `p`.
fn in_body(c: Cell, p: BlockPos) -> bool {
    p.x == c.0 && p.z == c.2 && (p.y == c.1 || p.y == c.1 + 1)
}

/// The face to click to put a block into `at` while standing in `c`.
pub fn placement_from(v: &dyn View, c: Cell, at: BlockPos) -> Option<(BlockPos, Face)> {
    if in_body(c, at) || !open(v, at) {
        return None;
    }
    ALL_FACES.into_iter().find_map(|side| {
        let support = at.offset(side);
        let face = side.opposite();
        (solid(v, support) && face_aim(v, c, support, face).is_some()).then_some((support, face))
    })
}

/// A standing player in `c` can break the block at `at` and is not standing on it.
pub fn diggable_from(v: &dyn View, c: Cell, at: BlockPos) -> bool {
    let own_column = at.x == c.0 && at.z == c.2 && at.y < c.1 + 2;
    !own_column && eye_to_box(cell_feet(c), at) <= 4.5 && visible_face(&|p| solid(v, p), eye(c), at).is_some()
}

/// The shortest safe walk from `from` to a cell where `ok` holds.
pub fn walk_to_where(v: &dyn View, from: Cell, ok: &dyn Fn(Cell) -> bool) -> Option<Vec<Cell>> {
    route(v, from, &|c| (c == from || safe_stand(v, c)) && ok(c))
}
