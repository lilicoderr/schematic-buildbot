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
    pub fn new(a: (i32, i32), b: (i32, i32)) -> Area {
        Area { min: (a.0.min(b.0), a.1.min(b.1)), max: (a.0.max(b.0), a.1.max(b.1)) }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// Blocks this bot placed.
    pub own: HashSet<BlockPos>,
    pub areas: Vec<Area>,
}

impl Rules {
    pub fn protected(&self, p: BlockPos) -> bool {
        let inside = |a: &Area| (a.min.0..=a.max.0).contains(&p.x) && (a.min.1..=a.max.1).contains(&p.z);
        self.areas.iter().any(inside)
    }
}

/// Blocks that only people (or generated structures) put down.
pub fn crafted(name: &str) -> bool {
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
    span().any(|dx| {
        span().any(|dy| {
            span().any(|dz| {
                let q = BlockPos::new(p.x + dx, p.y + dy, p.z + dz);
                view(q).is_some_and(crafted) && !rules.own.contains(&q)
            })
        })
    })
}

const SOIL: [&str; 9] = [
    "dirt", "grass_block", "podzol", "coarse_dirt", "rooted_dirt", "mud", "moss_block", "mycelium",
    "muddy_mangrove_roots",
];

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
    if !rooted {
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
