//! Which blocks the bot may go and mine: a hand-written list of blocks that world generation
//! places (the datapack says what a block drops, not where it is found). `effort` is a relative
//! search-and-travel cost per block; it only ranks alternatives.

use super::graph::Dimension;

/// `(effort, blocks)` in the Overworld.
const OVERWORLD: &[(f32, &str)] = &[
    (0.4, "dirt grass_block"),
    (0.5, "sand stone"),
    (0.7, "gravel"),
    (0.8, "granite diorite andesite sandstone"),
    (0.9, "deepslate"),
    (1.0, "oak_log tuff"),
    (1.05, "spruce_log birch_log"),
    (1.4, "jungle_log acacia_log dark_oak_log"),
    (1.6, "mangrove_log"),
    (1.8, "cherry_log"),
    (1.0, "oak_leaves spruce_leaves birch_leaves"),
    (1.5, "jungle_leaves acacia_leaves dark_oak_leaves mangrove_leaves cherry_leaves azalea_leaves flowering_azalea_leaves"),
    (1.5, "short_grass dandelion poppy"),
    (2.0, "coal_ore clay cactus sugar_cane"),
    (2.5, "copper_ore azure_bluet oxeye_daisy cornflower allium red_tulip orange_tulip white_tulip pink_tulip"),
    (2.5, "lily_of_the_valley fern tall_grass large_fern seagrass kelp vine dead_bush"),
    (2.8, "deepslate_coal_ore"),
    (3.0, "iron_ore snow_block snow pumpkin bamboo coarse_dirt moss_block mud red_sand red_sandstone terracotta"),
    (3.0, "calcite dripstone_block pointed_dripstone sunflower lilac rose_bush peony brown_mushroom red_mushroom"),
    (3.5, "deepslate_iron_ore deepslate_copper_ore white_terracotta orange_terracotta yellow_terracotta"),
    (3.5, "brown_terracotta red_terracotta light_gray_terracotta blue_orchid lily_pad glow_lichen"),
    (4.0, "melon rooted_dirt hanging_roots azalea flowering_azalea sweet_berry_bush pink_petals sea_pickle"),
    (5.0, "wheat carrots potatoes beetroots big_dripleaf small_dripleaf cocoa cave_vines amethyst_block"),
    (6.0, "redstone_ore deepslate_redstone_ore amethyst_cluster spore_blossom"),
    (7.0, "lapis_ore deepslate_lapis_ore"),
    (8.0, "gold_ore"),
    (9.0, "deepslate_gold_ore"),
    (12.0, "obsidian"),
    (15.0, "mossy_cobblestone cobweb"),
    (25.0, "deepslate_diamond_ore diamond_ore"),
    (40.0, "emerald_ore deepslate_emerald_ore"),
];

const NETHER: &[(f32, &str)] = &[
    (20.0, "netherrack magma_block"),
    (22.0, "soul_sand soul_soil basalt blackstone nether_quartz_ore glowstone crimson_stem warped_stem"),
    (24.0, "nether_gold_ore nether_wart_block warped_wart_block shroomlight crimson_fungus warped_fungus"),
    (24.0, "crimson_roots warped_roots nether_sprouts weeping_vines twisting_vines"),
    (40.0, "nether_wart gilded_blackstone crying_obsidian"),
    (80.0, "ancient_debris"),
];

const END: &[(f32, &str)] = &[(60.0, "end_stone"), (70.0, "chorus_plant"), (75.0, "chorus_flower")];

/// Every natural block as `(name, dimension, effort)`.
pub fn blocks() -> impl Iterator<Item = (&'static str, Dimension, f32)> {
    [(Dimension::Overworld, OVERWORLD), (Dimension::Nether, NETHER), (Dimension::End, END)]
        .into_iter()
        .flat_map(|(dim, rows)| rows.iter().flat_map(move |(effort, names)| names.split_whitespace().map(move |n| (n, dim, *effort))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_natural_block_exists_once() {
        let mut seen = std::collections::BTreeSet::new();
        for (name, _, _) in blocks() {
            assert!(super::super::data::Data::get().blocks.contains_key(name), "{name}");
            assert!(seen.insert(name), "{name} listed twice");
        }
    }
}
