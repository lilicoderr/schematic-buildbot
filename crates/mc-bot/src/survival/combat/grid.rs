//! The blocks a fight happens on, behind a trait so every decision can be tested on synthetic
//! worlds.

use crate::world::BlockPos;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Air,
    Solid,
    /// A solid block that somebody evidently placed (planks, glass, chest ...).
    Build,
    /// Lava, fire and other blocks that hurt.
    Hazard,
    Water,
    /// Not loaded: never walked into.
    Unknown,
}

impl Kind {
    pub fn is_solid(self) -> bool {
        matches!(self, Kind::Solid | Kind::Build | Kind::Unknown)
    }
}

pub trait Grid {
    fn kind(&self, p: BlockPos) -> Kind;
}

/// A flat synthetic world: solid below `floor`, air above, with overrides.
#[derive(Default, Clone)]
pub struct TestGrid {
    pub floor: i32,
    pub set: HashMap<BlockPos, Kind>,
}

impl TestGrid {
    pub fn flat(floor: i32) -> Self {
        TestGrid { floor, set: HashMap::new() }
    }
    /// Fill the cuboid between two corners (inclusive).
    pub fn fill(&mut self, a: (i32, i32, i32), b: (i32, i32, i32), kind: Kind) {
        for x in a.0.min(b.0)..=a.0.max(b.0) {
            for y in a.1.min(b.1)..=a.1.max(b.1) {
                for z in a.2.min(b.2)..=a.2.max(b.2) {
                    self.set.insert(BlockPos::new(x, y, z), kind);
                }
            }
        }
    }
}

impl Grid for TestGrid {
    fn kind(&self, p: BlockPos) -> Kind {
        *self.set.get(&p).unwrap_or(if p.y < self.floor { &Kind::Solid } else { &Kind::Air })
    }
}

/// Classify a block by name.
pub fn kind_of(name: &str) -> Kind {
    const HURT: [&str; 9] = ["lava", "fire", "soul_fire", "magma_block", "cactus", "campfire", "soul_campfire", "sweet_berry_bush", "powder_snow"];
    const PASS: [&str; 14] = ["air", "cave_air", "void_air", "short_grass", "tall_grass", "fern", "large_fern", "dead_bush", "dandelion", "poppy", "torch", "wall_torch", "snow", "end_portal"];
    const BUILT: [&str; 12] = ["_planks", "glass", "_door", "chest", "_bed", "furnace", "crafting_table", "_fence", "_stairs", "bricks", "_wool", "_slab"];
    if HURT.contains(&name) {
        Kind::Hazard
    } else if matches!(name, "water" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass") {
        Kind::Water
    } else if PASS.contains(&name) {
        Kind::Air
    } else if BUILT.iter().any(|p| name.contains(p)) {
        Kind::Build
    } else {
        Kind::Solid
    }
}
