//! Block classes the loop reasons about: what can be walked through, what hurts, what falls,
//! and what may be dug at all. Only natural terrain (and the bot's own scaffold) is ever dug
//! on the way, so structures somebody built are left alone.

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
    !passable(name) && !is_hazard(name) && !matches!(name, "magma_block" | "cactus" | "campfire" | "soul_campfire")
        && crate::nav::is_standable_surface(name, None)
}

pub fn is_ore(name: &str) -> bool {
    name.ends_with("_ore") || name == "ancient_debris"
}

/// Terrain the bot may remove to make its way.
pub fn natural(name: &str) -> bool {
    const EXACT: [&str; 31] = [
        "stone", "cobblestone", "deepslate", "cobbled_deepslate", "granite", "diorite", "andesite", "tuff", "calcite",
        "dripstone_block", "dirt", "coarse_dirt", "rooted_dirt", "grass_block", "podzol", "mycelium", "gravel", "sand",
        "red_sand", "sandstone", "red_sandstone", "clay", "terracotta", "mud", "moss_block", "snow_block",
        "netherrack", "basalt", "blackstone", "smooth_basalt", "snow",
    ];
    EXACT.contains(&name) || is_ore(name) || name.ends_with("_leaves") || name.ends_with("_log")
        || name.ends_with("_terracotta") && !name.contains("glazed") || passable(name)
}
