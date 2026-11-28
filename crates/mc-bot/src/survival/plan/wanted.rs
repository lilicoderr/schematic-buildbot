//! From a schematic to the items a survival player has to carry.

use crate::materials;
use crate::schematic::Schematic;
use std::collections::BTreeMap;

/// Blocks whose name is not the item that places them (`items_for` already handles walls,
/// doors, beds, slabs and pots).
const PLANTED: &[(&str, &str)] = &[
    ("wheat", "wheat_seeds"),
    ("carrots", "carrot"),
    ("potatoes", "potato"),
    ("beetroots", "beetroot_seeds"),
    ("sweet_berry_bush", "sweet_berries"),
    ("cave_vines", "glow_berries"),
    ("cave_vines_plant", "glow_berries"),
    ("cocoa", "cocoa_beans"),
    ("kelp_plant", "kelp"),
    ("bamboo_sapling", "bamboo"),
    ("tall_seagrass", "seagrass"),
    ("melon_stem", "melon_seeds"),
    ("attached_melon_stem", "melon_seeds"),
    ("pumpkin_stem", "pumpkin_seeds"),
    ("attached_pumpkin_stem", "pumpkin_seeds"),
    ("water_cauldron", "cauldron"),
    ("lava_cauldron", "cauldron"),
    ("powder_snow_cauldron", "cauldron"),
    ("weeping_vines_plant", "weeping_vines"),
    ("twisting_vines_plant", "twisting_vines"),
    ("big_dripleaf_stem", "big_dripleaf"),
    ("torchflower_crop", "torchflower_seeds"),
    ("pitcher_crop", "pitcher_pod"),
    ("candle_cake", "cake"),
];

/// The material list of a blueprint as survival items.
pub fn wanted_for(schematic: &Schematic) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for line in materials::list(schematic) {
        let name = line.item.strip_prefix("minecraft:").unwrap_or(&line.item);
        if matches!(name, "air" | "cave_air" | "void_air") {
            continue;
        }
        let item = PLANTED.iter().find(|p| p.0 == name).map_or(name, |p| p.1);
        let count = out.entry(item.to_string()).or_insert(0u32);
        *count = count.saturating_add(u32::try_from(line.count).unwrap_or(u32::MAX));
    }
    out
}
