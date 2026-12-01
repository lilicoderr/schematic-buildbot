//! Staying alive between tasks: when the bot is too hurt for risky work, when a creeper is to be
//! avoided, the way up to the surface, and the spare pickaxe. Pure rules; `care_run` applies them.

use super::ground::{falls, liquid, passable};
use super::safety::View;
use crate::nav::Cell;
use crate::survival::plan::data::Data;
use crate::survival::plan::tools::tool_of;
use crate::survival::plan::Inventory;
use crate::world::BlockPos;

/// Below this the bot stops risky work and heals.
pub const HURT_BELOW: f32 = 12.0;
/// Healed enough to go on: health and the food bar that lets it regenerate.
pub const FIT_HEALTH: f32 = 16.0;
pub const FIT_FOOD: i32 = 18;
/// No dig-down and no cave exploration below this.
pub const DIG_HEALTH: f32 = 14.0;
/// Distance kept from a creeper by a bot that cannot take a blast.
pub const CREEPER_GAP: f64 = 5.0;
/// Armor points that make a strike-and-back against a creeper worth it.
pub const STRIKE_ARMOR: u32 = 10;

/// Hysteresis: hurt below 12, fit again only at 16 health with 18 food (regeneration).
pub fn is_hurt(was: bool, health: f32, food: i32) -> bool {
    if was { !(health >= FIT_HEALTH && food >= FIT_FOOD) } else { health < HURT_BELOW }
}

pub fn may_dig_down(health: f32) -> bool {
    health >= DIG_HEALTH
}

/// Armor-aware vulnerability (AltoClef `isInDanger`): little armor makes even a middling health
/// bar dangerous. `(armor limit, health limit)` pairs are starting values.
pub const VULN_LOW_ARMOR: (u32, f32) = (5, 18.0);
pub const VULN_MID_ARMOR: (u32, f32) = (10, 10.0);
pub const VULN_HIGH_ARMOR: (u32, f32) = (15, 3.0);

pub fn vulnerable(armor: u32, health: f32) -> bool {
    (armor <= VULN_HIGH_ARMOR.0 && health < VULN_HIGH_ARMOR.1)
        || (armor < VULN_MID_ARMOR.0 && health < VULN_MID_ARMOR.1)
        || (armor < VULN_LOW_ARMOR.0 && health < VULN_LOW_ARMOR.1)
}

/// `may_dig_down` that also refuses a vulnerable bot.
pub fn may_dig_down_armored(health: f32, armor: u32) -> bool {
    may_dig_down(health) && !vulnerable(armor, health)
}

/// Below this height (or out at night) the bot goes only with a sword in hand.
pub const SWORD_DEPTH: i32 = 50;

/// Going down to `to` is allowed: never below [`SWORD_DEPTH`] unarmed.
pub fn may_descend_to(to: i32, armed: bool) -> bool {
    armed || to >= SWORD_DEPTH
}

/// Leaving shelter at night is allowed only armed.
pub fn may_go_out(night: bool, armed: bool) -> bool {
    armed || !night
}

/// Ticks before dusk (12000) at which a weak bot stops surface work, and the time of day it
/// may come out again (the sky is light by then).
pub const DUSK_MARGIN: i64 = 600;
pub const DAWN: i64 = 23000;
/// First light (owner's rule): the shelter may be left from here, and the bot waits sealed only
/// while a hostile is within [`PEEK_RANGE`] (zombies and skeletons burn in the sun).
pub const FIRST_LIGHT: i64 = 23000;
/// Blocks around the bot in which a hostile keeps it sealed at first light (the peek).
pub const PEEK_RANGE: f64 = 16.0;
/// Health from which the bot may leave the shelter at first light (the peek's health bar).
pub const PEEK_HEALTH: f32 = 12.0;
/// Rests (of 2 game seconds each) with no safe work in the sealed area before the bot leaves early
/// (armed, health fit, peek clear): a night is never spent idle in full (owner's rule).
pub const IDLE_ROUNDS_LEAVE: u32 = 30;
/// Armor points from which the bot braves the night (capacity covers a zombie or two).
pub const NIGHT_ARMOR: u32 = 10;

/// Dusk is near or the night is on, and the bot is too weakly armored for it: stay in shelter.
pub fn shelter_wanted(time: i64, armor: u32) -> bool {
    let t = time.rem_euclid(24000);
    armor < NIGHT_ARMOR && (12000 - DUSK_MARGIN..FIRST_LIGHT).contains(&t)
}

/// Eat first when the bar is not fit and the way leads below [`SWORD_DEPTH`] + 10.
pub fn eat_before_descent(to: i32, food: i32) -> bool {
    to < SWORD_DEPTH + 10 && food < FIT_FOOD
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Creeper {
    /// Far enough, or nothing to do about it.
    Ignore,
    /// Let the fight code have it (bow from range, strike and back, or nothing else left).
    Fight,
    /// Back along the known way until the gap is 5+ blocks.
    Retreat,
    /// Put a block between.
    Seal,
}

#[derive(Debug, Clone, Copy)]
pub struct Facts {
    pub health: f32,
    pub armor: u32,
    pub shield: bool,
    pub bow: bool,
    /// Distance to the nearest creeper.
    pub gap: f64,
    /// A known cell behind the bot is farther from the creeper.
    pub way_back: bool,
    pub blocks: bool,
}

pub fn creeper_plan(f: &Facts) -> Creeper {
    if f.gap > CREEPER_GAP + 3.0 {
        return Creeper::Ignore;
    }
    if f.bow && f.gap >= CREEPER_GAP {
        return Creeper::Fight;
    }
    if f.health >= DIG_HEALTH && f.armor >= STRIKE_ARMOR {
        return Creeper::Fight;
    }
    if f.health >= DIG_HEALTH && f.shield {
        return Creeper::Fight;
    }
    if f.gap >= CREEPER_GAP + 1.0 {
        return Creeper::Ignore;
    }
    if f.way_back {
        Creeper::Retreat
    } else if f.blocks {
        Creeper::Seal
    } else {
        Creeper::Fight
    }
}

/// The last trail cell next to `feet` that is farther from `threat` than `feet` is.
pub fn retreat_cell(trail: &[Cell], feet: Cell, threat: Cell) -> Option<Cell> {
    let d = |c: Cell| (c.0 - threat.0).pow(2) + (c.2 - threat.2).pow(2);
    trail.iter().rev().copied().find(|c| {
        *c != feet && (c.0 - feet.0).abs() + (c.2 - feet.2).abs() == 1 && (-1..=1).contains(&(c.1 - feet.1)) && d(*c) > d(feet)
    })
}

/// Blocks that only grow, live or are found on the surface.
pub fn surface_block(name: &str) -> bool {
    name.ends_with("_log") || name.ends_with("_leaves") || matches!(name, "sand" | "red_sand" | "sugar_cane" | "wheat" | "carrots" | "potatoes" | "grass_block" | "short_grass")
}

/// Whether everything wanted lives on the surface (logs, sand, cane, crops, animals).
pub fn surface_work(blocks: &[&str]) -> bool {
    !blocks.is_empty() && blocks.iter().all(|b| surface_block(b))
}

/// The blocks to break for one step of a staircase up (45 degrees) toward `dir`, if it is safe:
/// nothing that falls above the broken blocks, no liquid beside them, all of it known.
pub fn stair_up(view: &View, feet: Cell, dir: (i32, i32)) -> Option<Vec<BlockPos>> {
    let (x, y, z) = feet;
    let cells = [(x, y + 2, z), (x + dir.0, y + 1, z + dir.1), (x + dir.0, y + 2, z + dir.1)];
    let mut dig = Vec::new();
    for c in cells {
        let p = BlockPos::new(c.0, c.1, c.2);
        let name = view(p)?;
        let above = view(BlockPos::new(c.0, c.1 + 1, c.2))?;
        let below = view(BlockPos::new(c.0, c.1 - 1, c.2))?;
        if falls(above) || liquid(above) || liquid(name) || liquid(below) {
            return None;
        }
        let wet = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| view(BlockPos::new(c.0 + d.0, c.1, c.2 + d.1)).is_none_or(liquid));
        if wet || name == "bedrock" {
            return None;
        }
        if !passable(name) {
            if !super::ground::natural(name) || name.ends_with("_log") {
                return None;
            }
            dig.push(p);
        }
    }
    let floor = view(BlockPos::new(x + dir.0, y, z + dir.1))?;
    (!passable(floor) && !liquid(floor)).then_some(dig)
}

/// The two cells (foot, head) next to `feet` on the side `toward` lies on (the longer axis).
pub fn wall_cells(feet: Cell, toward: Cell) -> [BlockPos; 2] {
    let (dx, dz) = (toward.0 - feet.0, toward.2 - feet.2);
    let (sx, sz) = if dx.abs() >= dz.abs() { (dx.signum(), 0) } else { (0, dz.signum()) };
    [0, 1].map(|dy| BlockPos::new(feet.0 + sx, feet.1 + dy, feet.2 + sz))
}

/// The cells of the drop cloud, nearest to the death place first: radius `r` around, from two
/// below to one above.
pub fn sweep_cells(at: Cell, r: i32) -> Vec<Cell> {
    let mut out = Vec::new();
    for dy in -2..=1 {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx * dx + dz * dz <= r * r {
                    out.push((at.0 + dx, at.1 + dy, at.2 + dz));
                }
            }
        }
    }
    let key = |c: &Cell| (c.0 - at.0).pow(2) + (c.2 - at.2).pow(2) + 4 * (c.1 - at.1).pow(2);
    out.sort_by_key(|c| (key(c), *c));
    out
}

/// A tool with 10% or less of its durability left: crafted around before it breaks.
pub fn worn_out(item: &str, uses: u32) -> bool {
    u64::from(uses) * 10 <= u64::from(Data::get().durability(item).max(1))
}

/// Cobblestone that is plenty (a furnace and a spare are covered), and the sticks.
const SPARE_COBBLE: u32 = 40;

/// What to craft so that a pickaxe never breaks mid-work: a whole stone one at once when only
/// worn-out ones are left (`1`), and a second whole one when the bag already holds plenty of the
/// cheap materials (`2`).
pub fn spare_pickaxe(inv: &Inventory) -> Option<(&'static str, u32)> {
    let picks: Vec<(u8, bool)> = inv.tools.iter()
        .filter_map(|t| tool_of(&t.0).filter(|k| k.0.name() == "pickaxe").map(|k| (k.1, worn_out(&t.0, t.1))))
        .collect();
    let tier = picks.iter().map(|p| p.0).max()?;
    let whole = picks.iter().filter(|p| p.0 >= 1 && !p.1).count();
    if whole == 0 && picks.iter().any(|p| p.1) {
        return Some(("stone_pickaxe", 1));
    }
    let item = |n: &str| inv.items.get(n).copied().unwrap_or(0);
    let rich = item("cobblestone") >= SPARE_COBBLE && item("stick") >= 2;
    (tier == 1 && whole < 2 && rich).then_some(("stone_pickaxe", 2))
}

#[cfg(test)]
#[path = "care_tests.rs"]
mod tests;
