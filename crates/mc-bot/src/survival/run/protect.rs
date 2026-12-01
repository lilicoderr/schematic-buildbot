//! What must not be damaged: anything that may be somebody's work. Only clearly natural
//! terrain is dug, logs only as part of a wild tree, nothing close to crafted blocks, nothing
//! in an area the user protected. What the bot itself placed is on record and exempt.

use super::safety::View;
use crate::world::BlockPos;
use std::collections::HashSet;

/// How close (in every direction) a crafted block shields the terrain.
const MARGIN: i32 = 2;
/// The name the real world adapter gives leaves a player placed (`persistent=true`).
pub const PLAYER_LEAVES: &str = "player_leaves";

/// A protected rectangle of columns, both corners included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub min: (i32, i32),
    pub max: (i32, i32),
}

impl Area {
    pub fn contains(&self, p: BlockPos) -> bool {
        (self.min.0..=self.max.0).contains(&p.x) && (self.min.1..=self.max.1).contains(&p.z)
    }

    pub fn new(a: (i32, i32), b: (i32, i32)) -> Area {
        Area { min: (a.0.min(b.0), a.1.min(b.1)), max: (a.0.max(b.0), a.1.max(b.1)) }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// Blocks this bot placed.
    pub own: HashSet<BlockPos>,
    pub areas: Vec<Area>,
    /// The only areas that may be dug; `None` does not limit it.
    pub within: Option<Vec<Area>>,
    /// `--allow-gather-anywhere`: the bot may dig others' builds (the protection heuristics are off).
    pub anywhere: bool,
}

impl Rules {
    pub fn protected(&self, p: BlockPos) -> bool {
        self.areas.iter().any(|a| a.contains(p))
    }

    /// Whether the user allows digging at `p` (protected areas always win).
    pub fn may_dig_in(&self, p: BlockPos) -> bool {
        !self.protected(p) && self.within.as_ref().is_none_or(|w| w.iter().any(|a| a.contains(p)))
    }
}

/// Stone-like ground: natural rock and soil, and the cobblestone family (what the bot itself leaves
/// behind and what old walls are made of). Owner's rule: these are ordinary diggable ground and
/// never a sign of people; stone bricks and the other crafted blocks still are.
pub fn stone_like(name: &str) -> bool {
    name.contains("cobblestone") || name.contains("cobbled_deepslate") || (super::ground::natural(name) && !name.ends_with("_log") && !name.ends_with("_leaves"))
}

/// Blocks that only people (or generated structures) put down.
pub fn crafted(name: &str) -> bool {
    if stone_like(name) {
        return false;
    }
    const PARTS: [&str; 33] = [
        "planks", "stairs", "slab", "fence", "door", "glass", "brick", "wool", "carpet", "concrete", "torch",
        "lantern", "chest", "barrel", "furnace", "crafting_table", "_bed", "_sign", "rail", "ladder", "button",
        "pressure_plate", "anvil", "bookshelf", "stripped_", "polished_", "chiseled_", "cobblestone", "_wall",
        "scaffolding", "banner", "hay_block", "shulker_box",
    ];
    const EXACT: [&str; 14] = [
        "farmland", "dirt_path", "smooth_stone", "redstone_wire", "hopper", "lever", "flower_pot", "campfire",
        "composter", "cauldron", "bell", "smoker", "enchanting_table", PLAYER_LEAVES,
    ];
    EXACT.contains(&name) || PARTS.iter().any(|p| name.contains(p))
}

pub fn near_crafted(view: &View, rules: &Rules, p: BlockPos) -> bool {
    let span = || -MARGIN..=MARGIN;
    for dx in span() {
        for dy in span() {
            for dz in span() {
                let q = BlockPos::new(p.x + dx, p.y + dy, p.z + dz);
                if view(q).is_some_and(crafted) && !rules.own.contains(&q) {
                    return true;
                }
            }
        }
    }
    false
}

const SOIL: [&str; 9] = [
    "dirt", "grass_block", "podzol", "coarse_dirt", "rooted_dirt", "mud", "moss_block", "mycelium",
    "muddy_mangrove_roots",
];

/// Whether `p` is one of three or more logs in a level row: walls are, trunks (at most two
/// wide) are not.
fn in_log_line(view: &View, p: BlockPos) -> bool {
    let log = |x, z| view(BlockPos::new(p.x + x, p.y, p.z + z)).is_some_and(|n| n.ends_with("_log"));
    [(1, 0), (0, 1)].into_iter().any(|(ax, az)| {
        let count = |way: i32| (1..=2).take_while(|&i| log(ax * i * way, az * i * way)).count();
        count(1) + count(-1) >= 2
    })
}

/// Whether the log at `p` belongs to a tree that grew there: under it only trunk (or the gap
/// the bot cut) down to soil, wild leaves around and above it, and no placed ones.
pub fn wild_tree(view: &View, p: BlockPos) -> bool {
    let mut under = p.below();
    let mut rooted = false;
    for _ in 0..24 {
        match view(under) {
            Some(n) if n.ends_with("_log") || n.ends_with("_leaves") || n == "air" => under = under.below(),
            Some(n) => {
                rooted = SOIL.contains(&n);
                break;
            }
            None => break,
        }
    }
    if !rooted || in_log_line(view, p) {
        return false;
    }
    let mut wild = 0;
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in -1..=7 {
                match view(BlockPos::new(p.x + dx, p.y + dy, p.z + dz)) {
                    Some(PLAYER_LEAVES) => return false,
                    Some(n) if n.ends_with("_leaves") => wild += 1,
                    _ => {}
                }
            }
        }
    }
    wild >= 4
}

#[cfg(test)]
mod cobble_tests {
    use super::*;

    #[test]
    fn a_few_cobblestone_blocks_are_not_a_building_but_planks_are() {
        let rules = Rules::default();
        let p = BlockPos::new(0, 10, 0);
        let few = |q: BlockPos| Some(if q.y == 10 && q.x == 1 && q.z < 3 { "cobblestone" } else { "stone" });
        assert!(!near_crafted(&few, &rules, p));
        // owner's rule: a pile of cobblestone is not somebody's building either (ordinary ground)
        let pile = |q: BlockPos| Some(if q.y == 10 && q.x >= 1 { "cobblestone" } else { "stone" });
        assert!(!near_crafted(&pile, &rules, p));
        let planks = |q: BlockPos| Some(if q == BlockPos::new(1, 10, 0) { "oak_planks" } else { "stone" });
        assert!(near_crafted(&planks, &rules, p));
    }
}
