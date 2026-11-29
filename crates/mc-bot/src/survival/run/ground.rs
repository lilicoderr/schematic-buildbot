//! Block classes the loop reasons about: what can be walked through, what hurts, what falls,
//! and what counts as natural terrain (see `protect` for what may actually be dug).

use crate::survival::act::terrain::{is_hazard, is_passable};

pub fn passable(name: &str) -> bool {
    is_passable(name)
}

pub fn liquid(name: &str) -> bool {
    matches!(name, "water" | "lava" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass")
}

pub fn falls(name: &str) -> bool {
    matches!(name, "sand" | "red_sand" | "gravel" | "suspicious_sand" | "suspicious_gravel") || name.ends_with("_concrete_powder")
}

/// Whether the body may be on top of it.
pub fn carries(name: &str) -> bool {
    !passable(name) && !is_hazard(name) && !matches!(name, "lily_pad" | "magma_block" | "cactus" | "campfire" | "soul_campfire")
        && crate::nav::is_standable_surface(name, None)
}

pub fn is_ore(name: &str) -> bool {
    name.ends_with("_ore") || name == "ancient_debris"
}

/// Terrain the bot may remove to make its way.
pub fn natural(name: &str) -> bool {
    const EXACT: [&str; 23] = [
        "stone", "deepslate", "granite", "diorite", "andesite", "tuff", "calcite", "dripstone_block", "dirt",
        "coarse_dirt", "rooted_dirt", "grass_block", "podzol", "mycelium", "gravel", "sand", "red_sand", "clay",
        "mud", "moss_block", "netherrack", "basalt", "blackstone",
    ];
    let wood = name.ends_with("_log") && !name.starts_with("stripped_");
    let leaves = name.ends_with("_leaves") && name != "player_leaves";
    EXACT.contains(&name) || name == "snow" || is_ore(name) || wood || leaves || passable(name)
}
