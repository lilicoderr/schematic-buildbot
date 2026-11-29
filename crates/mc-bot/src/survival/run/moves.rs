//! The ways from one standing cell to a neighbour: walk, jump up, step down (stairs when it
//! has to dig), bridge over a gap, or pillar. Never straight down.

use super::ground::{carries, falls, liquid, passable};
use super::protect::Rules;
use super::safety::{at, no_lava_near, safe_to_dig, View};
use crate::nav::Cell;
use crate::survival::plan::tools::{dig_ticks, DigMods};
use crate::world::BlockPos;
use std::cell::RefCell;
use std::collections::HashMap;

const MAX_DROP: i32 = 3;
const MAX_DIG_TICKS: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Walk,
    Up,
    Down,
    Bridge,
    Pillar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub to: Cell,
    pub kind: Kind,
    /// Blocks to break first, in this order.
    pub digs: Vec<BlockPos>,
    pub cost: u32,
}

/// What the bot carries that changes which moves exist and what they cost.
#[derive(Debug, Clone, Default)]
pub struct Gear {
    pub tools: Vec<String>,
    /// Blocks in the inventory that can be placed underfoot.
    pub scaffold: u32,
    /// Whether the way may be dug at all.
    pub may_dig: bool,
    pub rules: Rules,
    /// Answers of the dig rules; a `Gear` lives for one search over an unchanging view.
    pub checked: RefCell<HashMap<BlockPos, bool>>,
}

impl Gear {
    pub fn ticks(&self, block: &str) -> Option<u32> {
        let tools = self.tools.iter().map(|t| Some(t.as_str()));
        std::iter::once(None).chain(tools).filter_map(|t| dig_ticks(block, t, DigMods::default())).min()
    }

    fn diggable(&self, view: &View, p: BlockPos) -> bool {
        *self.checked.borrow_mut().entry(p).or_insert_with(|| safe_to_dig(view, &self.rules, p))
    }

    /// Adds to `digs` what must go so that the cells are free; the cost, or `None` if blocked.
    fn clear(&self, view: &View, cells: &[BlockPos], digs: &mut Vec<BlockPos>) -> Option<u32> {
        let mut cost = 0;
        for &p in cells {
            let name = view(p)?;
            if passable(name) {
                continue;
            }
            if !self.may_dig || !self.diggable(view, p) {
                return None;
            }
            cost += 5 + 2 * self.ticks(name).filter(|t| *t <= MAX_DIG_TICKS)?;
            digs.push(p);
        }
        Some(cost)
    }
}

fn floor_ok(view: &View, c: Cell) -> bool {
    view(at((c.0, c.1 - 1, c.2))).is_some_and(carries)
}

pub fn moves(view: &View, gear: &Gear, from: Cell) -> Vec<Move> {
    let (x, y, z) = from;
    let mut out = Vec::new();
    let mut push = |to: Cell, kind: Kind, digs: Vec<BlockPos>, cost: u32| {
        if no_lava_near(view, to) {
            out.push(Move { to, kind, digs, cost });
        }
    };
    let pos = BlockPos::new;
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (nx, nz) = (x + dx, z + dz);
        let level = (nx, y, nz);
        let mut digs = Vec::new();
        if let Some(c) = gear.clear(view, &[pos(nx, y + 1, nz), pos(nx, y, nz)], &mut digs) {
            if floor_ok(view, level) {
                push(level, Kind::Walk, digs, 10 + c);
            } else if gear.scaffold > 0 && !gear.rules.protected(pos(nx, y - 1, nz)) && view(pos(nx, y - 1, nz)).is_some_and(|n| passable(n) && !liquid(n)) {
                push(level, Kind::Bridge, digs, 70 + c);
            }
        }
        let up = (nx, y + 1, nz);
        let mut digs = Vec::new();
        if floor_ok(view, up) {
            if let Some(c) = gear.clear(view, &[pos(x, y + 2, z), pos(nx, y + 2, nz), pos(nx, y + 1, nz)], &mut digs) {
                push(up, Kind::Up, digs, 14 + c);
            }
        }
        for drop in 1..=MAX_DROP {
            let down = (nx, y - drop, nz);
            if !floor_ok(view, down) {
                continue;
            }
            let column: Vec<BlockPos> = (y - drop..=y + 1).rev().map(|yy| pos(nx, yy, nz)).collect();
            let mut digs = Vec::new();
            if let Some(c) = gear.clear(view, &column, &mut digs) {
                // longer drops are only taken through open air
                if drop == 1 || digs.is_empty() {
                    push(down, Kind::Down, digs, 12 + c);
                }
            }
            break;
        }
    }
    let mut digs = Vec::new();
    let above_falls = view(pos(x, y + 2, z)).is_some_and(falls);
    if gear.scaffold > 0 && !above_falls && !gear.rules.protected(pos(x, y, z)) {
        if let Some(c) = gear.clear(view, &[pos(x, y + 2, z)], &mut digs) {
            push((x, y + 1, z), Kind::Pillar, digs, 80 + c);
        }
    }
    out
}
