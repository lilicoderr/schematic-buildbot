//! The loaded chunks as a [`navx::Grid`], so the cost-based planner sees what the bot sees.

use super::terrain;
use crate::chunks::ChunkStore;
use crate::data::Tables;
use crate::nav::{is_standable_surface, Cell};
use crate::navx::{Blk, Grid};
use crate::world::BlockPos;

/// What a block means for movement. Anything we cannot judge is treated as a wall we must not
/// stand on, enter or break (`Hazard`), never as free space.
pub fn classify(name: &str) -> Blk {
    if terrain::is_passable(name) {
        return Blk::Air;
    }
    match name {
        "water" | "bubble_column" => Blk::Water,
        "lava" => Blk::Lava,
        "ladder" | "vine" => Blk::Climb,
        "bedrock" | "obsidian" | "crying_obsidian" | "barrier" | "end_portal_frame" | "reinforced_deepslate" => Blk::Hard,
        "fire" | "soul_fire" | "magma_block" | "cactus" | "campfire" | "soul_campfire" | "sweet_berry_bush" | "powder_snow"
        | "cobweb" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" | "wither_rose" => Blk::Hazard,
        _ if !is_standable_surface(name, None) => Blk::Hazard,
        _ => Blk::Solid,
    }
}

pub struct ChunkGrid<'a> {
    pub tables: &'a Tables,
    pub chunks: &'a ChunkStore,
}

impl Grid for ChunkGrid<'_> {
    fn at(&self, c: Cell) -> Blk {
        // unloaded: a wall nobody may break, so plans stay inside what we know
        terrain::block_at(self.tables, self.chunks, BlockPos::new(c.0, c.1, c.2)).map_or(Blk::Hard, classify)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_classified_for_movement() {
        assert_eq!(classify("air"), Blk::Air);
        assert_eq!(classify("stone"), Blk::Solid);
        assert_eq!(classify("water"), Blk::Water);
        assert_eq!(classify("lava"), Blk::Lava);
        assert_eq!(classify("cactus"), Blk::Hazard);
        assert_eq!(classify("ladder"), Blk::Climb);
        assert_eq!(classify("bedrock"), Blk::Hard);
        assert_eq!(classify("oak_fence"), Blk::Hazard, "no top to stand on");
        assert!(!Blk::Hazard.passable() && !Blk::Hazard.full());
    }
}
