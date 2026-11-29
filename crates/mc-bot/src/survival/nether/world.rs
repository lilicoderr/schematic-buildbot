//! The block view all nether logic reads, and a synthetic world for tests.

use crate::chunks::ChunkStore;
use crate::data::Tables;
use crate::survival::act::terrain::is_passable;
use crate::world::BlockPos;

/// Read access to blocks. `None` means unknown (chunk not loaded); unknown is never safe.
pub trait View {
    fn block(&self, p: BlockPos) -> Option<&'static str>;

    /// For water and lava: the block's `level` property (0 is a source).
    fn fluid_level(&self, p: BlockPos) -> Option<u8>;
}

/// Blocks without a collision body that the bot may move through. Fire and fluids are not open.
pub fn is_open_name(name: &str) -> bool {
    const NETHER: [&str; 4] = ["crimson_roots", "warped_roots", "nether_sprouts", "nether_portal"];
    is_passable(name) || NETHER.contains(&name)
}

pub fn is_fluid(name: &str) -> bool {
    matches!(name, "lava" | "water" | "bubble_column")
}

pub fn is_gravity(name: &str) -> bool {
    matches!(name, "sand" | "red_sand" | "gravel" | "suspicious_sand" | "suspicious_gravel") || name.ends_with("_concrete_powder")
}

pub fn open(v: &dyn View, p: BlockPos) -> bool {
    v.block(p).is_some_and(is_open_name)
}

pub fn is(v: &dyn View, p: BlockPos, name: &str) -> bool {
    v.block(p) == Some(name)
}

/// A known block with a collision body (not open, not a fluid, not fire).
pub fn solid(v: &dyn View, p: BlockPos) -> bool {
    v.block(p).is_some_and(|n| !is_open_name(n) && !is_fluid(n) && !n.ends_with("fire"))
}

/// The loaded chunks of a live connection.
pub struct ChunkView<'a> {
    pub tables: &'a Tables,
    pub chunks: &'a ChunkStore,
}

impl View for ChunkView<'_> {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        self.tables.block_of_state(self.chunks.state(p)?)
    }

    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        let state = self.chunks.state(p)?;
        let name = self.tables.block_of_state(state)?;
        let first = self.tables.blocks.iter().find(|b| b.0 == name)?.1;
        matches!(name, "water" | "lava").then(|| (state - first) as u8)
    }
}

#[cfg(test)]
pub mod synth {
    use super::View;
    use crate::world::BlockPos;
    use std::collections::HashMap;

    /// Air everywhere above `floor_y`, `ground` at and below it; edits override.
    pub struct Synth {
        pub floor_y: i32,
        pub ground: &'static str,
        pub edits: HashMap<BlockPos, (&'static str, u8)>,
    }

    impl Synth {
        pub fn flat(ground: &'static str) -> Self {
            Synth { floor_y: 63, ground, edits: HashMap::new() }
        }

        pub fn set(&mut self, p: BlockPos, name: &'static str) {
            self.edits.insert(p, (name, 0));
        }

        pub fn fill(&mut self, x: (i32, i32), y: (i32, i32), z: (i32, i32), name: &'static str) {
            for a in x.0..=x.1 {
                for b in y.0..=y.1 {
                    for c in z.0..=z.1 {
                        self.set(BlockPos::new(a, b, c), name);
                    }
                }
            }
        }
    }

    impl View for Synth {
        fn block(&self, p: BlockPos) -> Option<&'static str> {
            let base = if p.y <= self.floor_y { self.ground } else { "air" };
            Some(self.edits.get(&p).map_or(base, |e| e.0))
        }

        fn fluid_level(&self, p: BlockPos) -> Option<u8> {
            matches!(self.block(p)?, "water" | "lava").then(|| self.edits.get(&p).map_or(0, |e| e.1))
        }
    }
}
