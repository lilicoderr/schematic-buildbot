//! Items the bot cannot get by mining, crafting or smelting alone, and items survival never gives.

use super::graph::ManualReason;

const CREATIVE_ONLY: &str = "bedrock barrier light command_block chain_command_block repeating_command_block \
    command_block_minecart structure_block structure_void jigsaw end_portal_frame spawner trial_spawner vault \
    budding_amethyst reinforced_deepslate petrified_oak_slab player_head knowledge_book debug_stick frogspawn \
    chorus_plant suspicious_sand suspicious_gravel";

const MOB: &str = "string bone gunpowder slime_ball ender_pearl blaze_rod breeze_rod ghast_tear spider_eye rotten_flesh \
    leather rabbit_hide feather ink_sac glow_ink_sac phantom_membrane shulker_shell prismarine_shard \
    prismarine_crystals turtle_scute armadillo_scute wither_skeleton_skull skeleton_skull zombie_head creeper_head \
    piglin_head dragon_head dragon_egg nether_star egg milk_bucket honeycomb honey_bottle white_wool beef porkchop \
    chicken mutton rabbit cod salmon nautilus_shell trident totem_of_undying turtle_egg sniffer_egg frog_spawn \
    ochre_froglight verdant_froglight pearlescent_froglight creeper_banner_pattern";

const LOOT: &str = "netherite_upgrade_smithing_template heart_of_the_sea echo_shard saddle name_tag trial_key \
    ominous_trial_key heavy_core enchanted_golden_apple elytra goat_horn wet_sponge sponge bell";

/// `(result, input, what to do in the world)`; `*` matches any prefix.
const ACTIONS: &[(&str, &str, &str)] = &[
    ("carved_pumpkin", "pumpkin", "use shears on a placed pumpkin"),
    ("dirt_path", "dirt", "use a shovel on dirt where it is built"),
    ("farmland", "dirt", "use a hoe on dirt where it is built"),
    ("exposed_copper", "copper_block", "wait for placed copper to oxidize"),
    ("weathered_copper", "copper_block", "wait for placed copper to oxidize"),
    ("oxidized_copper", "copper_block", "wait for placed copper to oxidize"),
];

pub fn creative_only(item: &str) -> bool {
    CREATIVE_ONLY.split_whitespace().any(|w| w == item) || item.ends_with("_spawn_egg") || item.starts_with("infested_")
}

/// A step the player (or a later feature) has to do: why, the items it uses up, and a hint.
#[derive(Debug, Clone)]
pub struct Rule {
    pub reason: ManualReason,
    pub inputs: Vec<(String, u32)>,
    pub hint: String,
}

fn rule(reason: ManualReason, inputs: &[&str], hint: &str) -> Rule {
    Rule { reason, inputs: inputs.iter().map(|i| (i.to_string(), 1)).collect(), hint: hint.into() }
}

/// Known hand-work. `None` means there is no special rule (a recipe or block may give the item).
pub fn known(item: &str) -> Option<Rule> {
    if let Some((_, input, hint)) = ACTIONS.iter().find(|a| a.0 == item) {
        return Some(rule(ManualReason::WorldAction, &[input], hint));
    }
    if let Some(log) = item.strip_prefix("stripped_") {
        if item.ends_with("_log") || item.ends_with("_wood") || item.ends_with("_stem") || item.ends_with("_hyphae") || log == "bamboo_block" {
            return Some(rule(ManualReason::WorldAction, &[log], "use an axe on the placed block"));
        }
    }
    if let Some(color) = item.strip_suffix("_concrete") {
        let powder = format!("{color}_concrete_powder");
        return Some(rule(ManualReason::WorldAction, &[&powder], "place the powder next to water, then mine it with a pickaxe"));
    }
    if matches!(item, "water_bucket" | "lava_bucket" | "powder_snow_bucket") {
        return Some(rule(ManualReason::FillBucket, &["bucket"], "fill the bucket at a source"));
    }
    if MOB.split_whitespace().any(|w| w == item) {
        return Some(rule(ManualReason::MobDrop, &[], "comes from animals or monsters"));
    }
    if LOOT.split_whitespace().any(|w| w == item) || item.ends_with("_smithing_template") || item.ends_with("_pottery_sherd") || item.starts_with("music_disc_") {
        return Some(rule(ManualReason::Loot, &[], "found in structure chests or similar loot"));
    }
    None
}
