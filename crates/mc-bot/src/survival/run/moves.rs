//! The ways from one standing cell to a neighbour: walk, jump up, step down (stairs when it
//! has to dig), bridge over a gap, or pillar. Never straight down.

use super::ground::{carries, falls, liquid, passable};
use super::protect::Rules;
use super::safety::{at, no_lava_near, safe_to_dig_with, View};
use crate::nav::Cell;
use crate::survival::plan::tools::{dig_ticks, DigMods};
use crate::world::BlockPos;
use std::cell::RefCell;
use std::collections::HashMap;

const MAX_DROP: i32 = 3;
/// From a tree top there is often no other way down: this fall costs at most 3 health.
const CANOPY_DROP: i32 = 6;
const MAX_DIG_TICKS: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Walk,
    Up,
    Down,
    Bridge,
    Pillar,
    /// One block up through water the bot is already in.
    Swim,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub to: Cell,
    pub kind: Kind,
    /// Blocks to break first, in this order.
    pub digs: Vec<BlockPos>,
    pub cost: u32,
}

/// How the planner treats water that is not yet around the bot (see `water::choose`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WaterMode {
    /// Swim at the surface where that is quickest.
    #[default]
    Free,
    /// Stay out of it (the detour was chosen); a bot already in the water may still leave it.
    Never,
    /// Cross on placed blocks: swimming costs more than bridging.
    Bridge,
}

/// What the bot carries that changes which moves exist and what they cost.
#[derive(Debug, Clone, Default)]
pub struct Gear {
    pub tools: Vec<String>,
    /// Blocks in the inventory that can be placed underfoot.
    pub scaffold: u32,
    /// Whether the way may be dug at all.
    pub may_dig: bool,
    pub water: WaterMode,
    /// Blocks already swum in a row before this search (the cap counts them when the bot is wet).
    pub swim_run: u32,
    /// Dry ground found earlier in the same water (tried first when the bot is still wet).
    pub shore: Option<Cell>,
    /// Set by a search that found dry ground: the cell it leads to (read back by the caller).
    pub found: RefCell<Option<Cell>>,
    pub rules: Rules,
    /// Answers of the dig rules; a `Gear` lives for one search over an unchanging view.
    pub checked: RefCell<HashMap<BlockPos, bool>>,
    /// Whether a block of space holds any sign of people (see `built_near_with`).
    pub signs: RefCell<HashMap<(i32, i32, i32), bool>>,
}

impl Gear {
    pub fn ticks(&self, block: &str) -> Option<u32> {
        let tools = self.tools.iter().map(|t| Some(t.as_str()));
        std::iter::once(None).chain(tools).filter_map(|t| dig_ticks(block, t, DigMods::default())).min()
    }

    /// Cost of one block swum at the surface: walking is 10, so a detour under twice as long wins.
    fn swim_cost(&self) -> u32 {
        if self.water == WaterMode::Bridge {
            120
        } else {
            20
        }
    }

    pub fn diggable(&self, view: &View, p: BlockPos) -> bool {
        *self.checked.borrow_mut().entry(p).or_insert_with(|| {
            let has_sign = |c: (i32, i32, i32)| {
                *self.signs.borrow_mut().entry(c).or_insert_with(|| {
                    let k = super::structure::CELL;
                    (0..k).any(|x| (0..k).any(|y| (0..k).any(|z| view(BlockPos::new(c.0 * k + x, c.1 * k + y, c.2 * k + z)).is_some_and(super::structure::sign_of_people))))
                })
            };
            safe_to_dig_with(view, &self.rules, p, &has_sign)
        })
    }

    /// Adds to `digs` what must go so that the cells are free; the cost, or `None` if blocked.
    fn clear(&self, view: &View, cells: &[BlockPos], wet: bool, digs: &mut Vec<BlockPos>) -> Option<u32> {
        let mut cost = 0;
        for &p in cells {
            let name = view(p)?;
            if passable(name) || (wet && name == "water") {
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

fn pos_below(c: Cell) -> BlockPos {
    BlockPos::new(c.0, c.1 - 1, c.2)
}

/// A water cell with air above: the bot can swim there with its head out.
fn surface(view: &View, c: Cell) -> bool {
    view(at(c)) == Some("water") && view(at((c.0, c.1 + 1, c.2))).is_some_and(passable)
}

/// Water over the head: the bot cannot breathe there.
fn deep(view: &View, c: Cell) -> bool {
    view(at(c)) == Some("water") && view(at((c.0, c.1 + 1, c.2))) == Some("water")
}

fn floor_ok(view: &View, c: Cell) -> bool {
    view(at((c.0, c.1 - 1, c.2))).is_some_and(carries)
}

pub fn moves(view: &View, gear: &Gear, from: Cell) -> Vec<Move> {
    let (x, y, z) = from;
    // a bot already in water may wade through it to get out; it never walks in by itself
    let wet = view(at(from)) == Some("water");
    // only one already under water may go through deep water (to get out); no one dives in by choice
    let drowning = wet && deep(view, from);
    let mut out = Vec::new();
    let on_leaves = view(pos_below(from)).is_some_and(|n| n.ends_with("leaves"));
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
        let swims = surface(view, level) && (wet || gear.water != WaterMode::Never);
        if let Some(c) = gear.clear(view, &[pos(nx, y + 1, nz), pos(nx, y, nz)], wet || swims, &mut digs) {
            // swimming at the surface (or, once wet, through deeper water) costs extra
            if swims || (wet && view(at(level)) == Some("water")) {
                if drowning || !deep(view, level) {
                    push(level, Kind::Walk, digs, gear.swim_cost() + c);
                }
            } else if floor_ok(view, level) {
                push(level, Kind::Walk, digs, 10 + c);
            } else if !wet && gear.scaffold > 0 && !gear.rules.protected(pos(nx, y - 1, nz)) && view(pos(nx, y - 1, nz)).is_some_and(|n| (passable(n) && !liquid(n)) || n == "water") {
                push(level, Kind::Bridge, digs, 70 + c);
            }
        }
        let up = (nx, y + 1, nz);
        let mut digs = Vec::new();
        if floor_ok(view, up) {
            if let Some(c) = gear.clear(view, &[pos(x, y + 2, z), pos(nx, y + 2, nz), pos(nx, y + 1, nz)], wet, &mut digs) {
                push(up, Kind::Up, digs, 14 + c);
            }
        }
        let deepest = if on_leaves { CANOPY_DROP } else { MAX_DROP };
        for drop in 1..=deepest {
            let down = (nx, y - drop, nz);
            let splash = surface(view, down) && (wet || gear.water != WaterMode::Never);
            if !splash && !floor_ok(view, down) {
                continue;
            }
            if !drowning && !splash && view(at(down)) == Some("water") {
                break;
            }
            let column: Vec<BlockPos> = (y - drop..=y + 1).rev().map(|yy| pos(nx, yy, nz)).collect();
            let mut digs = Vec::new();
            if let Some(c) = gear.clear(view, &column, wet || splash, &mut digs) {
                // longer drops are only taken through open air
                if drop == 1 || digs.is_empty() {
                    // the hurt from a long fall makes it the last choice
                    let hurt = 60 * (drop - MAX_DROP).max(0) as u32;
                    let wade = if splash {
                        gear.swim_cost() / 2 + 20
                    } else {
                        hurt
                    };
                    push(down, Kind::Down, digs, 12 + wade + c);
                }
            }
            break;
        }
    }
    // up toward the surface, as far as the water goes
    if wet && view(pos(x, y + 1, z)) == Some("water") && view(pos(x, y + 2, z)).is_some_and(|n| passable(n) || n == "water") {
        push((x, y + 1, z), Kind::Swim, Vec::new(), 20);
    }
    let mut digs = Vec::new();
    let above_falls = view(pos(x, y + 2, z)).is_some_and(falls);
    if !wet && gear.scaffold > 0 && !above_falls && !gear.rules.protected(pos(x, y, z)) {
        if let Some(c) = gear.clear(view, &[pos(x, y + 2, z)], wet, &mut digs) {
            push((x, y + 1, z), Kind::Pillar, digs, 80 + c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A deep lake (water y 52..=62, floor at 51) for x >= 1; dry land (top at y 62) for x <= 0.
    fn lake(p: BlockPos) -> &'static str {
        match (p.x >= 1, p.y) {
            (_, 51) | (false, ..=61) => "stone",
            (true, 52..=62) => "water",
            _ => "air",
        }
    }

    #[test]
    fn never_dives_into_deep_water() {
        let view = |p: BlockPos| Some(lake(p));
        let gear = Gear::default();
        // on the shore and at the surface: no move may end in water with water above it
        for from in [(0, 63, 0), (1, 62, 0), (2, 62, 0)] {
            for m in moves(&view, &gear, from) {
                let deep_end = view(BlockPos::new(m.to.0, m.to.1, m.to.2)) == Some("water") && view(BlockPos::new(m.to.0, m.to.1 + 1, m.to.2)) == Some("water");
                assert!(!deep_end, "from {from:?} {m:?}");
            }
        }
        // already submerged: the way out stays open
        assert!(moves(&view, &gear, (3, 55, 0)).iter().any(|m| m.kind == Kind::Swim));
    }
}
