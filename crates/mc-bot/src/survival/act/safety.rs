//! What the bot refuses to break: anything that would hurt it, and (when gathering) anything
//! that looks like somebody's work. Pure, over a "block name at" function (`None`: unloaded).

use super::walk::rest_height;
use crate::survival::run::protect::{wild_tree, PLAYER_LEAVES};
use crate::survival::run::structure::built_near;
use crate::world::{BlockPos, Face, Vec3};

/// Falls up to this height do no damage.
pub const SAFE_FALL: f64 = 3.0;

pub type Names<'a> = dyn Fn(BlockPos) -> Option<&'static str> + 'a;

fn is_liquid(name: &str) -> bool {
    matches!(name, "water" | "lava" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass")
}

/// Blocks that drop when what is under them goes.
pub fn falls(name: &str) -> bool {
    matches!(name, "sand" | "red_sand" | "gravel" | "suspicious_sand" | "suspicious_gravel" | "dragon_egg")
        || name.ends_with("_concrete_powder")
        || name.ends_with("anvil")
}

/// Why breaking `pos` would endanger a bot standing at `feet`; `None` if it would not.
/// `solid` says what carries the bot.
pub fn dig_hazard(names: &Names, solid: &dyn Fn(BlockPos) -> bool, pos: BlockPos, feet: Vec3) -> Option<String> {
    const OPENS: [Face; 5] = [Face::Up, Face::North, Face::South, Face::West, Face::East];
    if OPENS.iter().any(|f| names(pos.offset(*f)) == Some("lava")) || names(pos.below()) == Some("lava") {
        return Some("lava touches the block".into());
    }
    let rest = rest_height(&|p| p != pos && solid(p), feet);
    let drop = feet.y - rest;
    if drop > SAFE_FALL + 1e-6 {
        return Some(format!("the bot would drop {drop:.1} blocks"));
    }
    let columns = [-0.3, 0.3].into_iter().flat_map(|dx| [-0.3, 0.3].map(|dz| ((feet.x + dx).floor() as i32, (feet.z + dz).floor() as i32)));
    if drop > 1e-6 {
        // everything the body passes through or lands on
        for (x, z) in columns.clone() {
            for y in (rest.floor() as i32 - 1)..=feet.y.floor() as i32 {
                let p = BlockPos::new(x, y, z);
                match names(p) {
                    None => return Some("the bot would drop into an unloaded chunk".into()),
                    Some(n) if p != pos && (is_liquid(n) || matches!(n, "fire" | "magma_block" | "cactus" | "powder_snow")) => {
                        return Some(format!("the bot would drop onto or into {n}"));
                    }
                    _ => {}
                }
            }
        }
    }
    let overhead = pos.y as f64 > feet.y && columns.into_iter().any(|c| c == (pos.x, pos.z));
    let above = names(pos.offset(Face::Up));
    (overhead && above.is_some_and(falls)).then(|| "a falling block would land on the bot".to_string())
}

/// Blocks the world generator makes that may be gathered. Anything else is never gathered.
pub fn is_natural(name: &str) -> bool {
    const EXACT: [&str; 37] = [
        "stone", "granite", "diorite", "andesite", "deepslate", "tuff", "calcite", "dirt", "grass_block",
        "coarse_dirt", "podzol", "rooted_dirt", "mud", "clay", "sand", "red_sand", "gravel", "sandstone",
        "red_sandstone", "netherrack", "basalt", "blackstone", "end_stone", "soul_sand", "soul_soil", "snow",
        "snow_block", "ice", "packed_ice", "obsidian", "terracotta", "moss_block", "dripstone_block",
        "short_grass", "tall_grass", "sugar_cane", "cactus",
    ];
    let log = (name.ends_with("_log") || name.ends_with("_stem")) && !name.starts_with("stripped_");
    EXACT.contains(&name) || log || name.ends_with("_leaves") || name.ends_with("_ore")
}

/// Blocks that mean somebody built here.
pub fn is_man_made(name: &str) -> bool {
    const PARTS: [&str; 20] = [
        "_planks", "glass", "bricks", "_stairs", "_slab", "_door", "fence", "_wall", "torch", "_wool", "concrete",
        "stripped_", "chest", "_bed", "_sign", "lantern", "polished_", "chiseled_", "_carpet", "_button",
    ];
    const EXACT: [&str; 14] = [
        "cobblestone", "crafting_table", "furnace", "blast_furnace", "smoker", "barrel", "ladder", "rail",
        "iron_bars", "bookshelf", "farmland", "hay_block", "anvil", "iron_block",
    ];
    EXACT.contains(&name) || PARTS.iter().any(|p| name.contains(p))
}

/// Why gathering must leave `pos` alone. `protected` holds cells nobody may gather: a caller's
/// protect list and the blocks the bot placed itself.
pub fn gather_refusal(names: &Names, protected: &dyn Fn(BlockPos) -> bool, pos: BlockPos) -> Option<String> {
    let name = names(pos)?;
    if protected(pos) {
        return Some(format!("{name} at {pos:?} is protected or was placed by the bot"));
    }
    if !is_natural(name) {
        return Some(format!("{name} is not a natural block"));
    }
    let around = (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| BlockPos::new(pos.x + x, pos.y + y, pos.z + z))));
    for p in around {
        if let Some(n) = names(p).filter(|n| is_man_made(n)) {
            return Some(format!("{name} at {pos:?} is next to {n}: it may be part of a building"));
        }
        if protected(p) && names(p).is_some_and(|n| n.ends_with("_log")) {
            return Some(format!("{name} at {pos:?} is next to a protected block"));
        }
    }
    if let Some(why) = built_near(names, &|_| false, pos) {
        return Some(format!("{name} at {pos:?} may be somebody's: {why}"));
    }
    let above = names(pos.offset(Face::Up));
    if above.is_some_and(falls) {
        return Some(format!("{} rests on the block and would fall", above.unwrap_or_default()));
    }
    let wet = [Face::Up, Face::North, Face::South, Face::West, Face::East].iter().any(|f| names(pos.offset(*f)).is_some_and(is_liquid));
    wet.then(|| format!("liquid touches {name} at {pos:?}"))
}

/// Why gathering must leave a log or leaves alone: leaves a player placed, or a log that is not
/// part of a wild tree. `names` must report placed leaves as [`PLAYER_LEAVES`].
pub fn tree_refusal(names: &Names, pos: BlockPos) -> Option<String> {
    match names(pos)? {
        PLAYER_LEAVES => Some(format!("the leaves at {pos:?} were placed by a player")),
        n if n.ends_with("_log") && !wild_tree(names, pos) => Some(format!("{n} at {pos:?} is not part of a wild tree")),
        _ => None,
    }
}

#[cfg(test)]
#[path = "safety_tests.rs"]
mod tests;
