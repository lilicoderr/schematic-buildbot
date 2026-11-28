//! Tool tiers, harvest requirements and the digging time formula of 1.21.1 (rules read from the
//! decompiled server, re-implemented; see docs/SURVIVAL.md).

use super::data::{BlockFacts, Data};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Shears,
}

/// `(item prefix, harvest level, speed)`, cheapest harvest level first.
pub const TIERS: [(&str, u8, f32); 6] =
    [("wooden", 0, 2.0), ("stone", 1, 4.0), ("iron", 2, 6.0), ("diamond", 3, 8.0), ("netherite", 4, 9.0), ("golden", 0, 12.0)];

impl ToolKind {
    pub fn name(self) -> &'static str {
        match self {
            ToolKind::Pickaxe => "pickaxe",
            ToolKind::Axe => "axe",
            ToolKind::Shovel => "shovel",
            ToolKind::Hoe => "hoe",
            ToolKind::Shears => "shears",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        [ToolKind::Pickaxe, ToolKind::Axe, ToolKind::Shovel, ToolKind::Hoe, ToolKind::Shears].into_iter().find(|k| k.name() == s)
    }

    /// The tool item of a harvest level (the planner only ever makes wood, stone, iron, diamond).
    pub fn item(self, tier: u8) -> String {
        match self {
            ToolKind::Shears => "shears".into(),
            _ => format!("{}_{}", TIERS[tier.min(4) as usize].0, self.name()),
        }
    }
}

/// `(kind, harvest level, speed)` of a tool item.
pub fn tool_of(item: &str) -> Option<(ToolKind, u8, f32)> {
    if item == "shears" {
        return Some((ToolKind::Shears, 0, 1.0));
    }
    let (prefix, kind) = item.split_once('_')?;
    let kind = ToolKind::from_name(kind)?;
    TIERS.iter().find(|t| t.0 == prefix).map(|t| (kind, t.1, t.2))
}

/// Dig speed of a held item against a block, before enchantments and effects.
fn base_speed(block: &str, facts: &BlockFacts, tool: Option<&str>) -> f32 {
    match tool.and_then(tool_of) {
        Some((ToolKind::Shears, ..)) => {
            if block == "cobweb" || block.ends_with("_leaves") {
                15.0
            } else if block.ends_with("_wool") {
                5.0
            } else if block == "vine" || block == "glow_lichen" {
                2.0
            } else {
                1.0
            }
        }
        Some((kind, _, speed)) if facts.mineable.contains(&kind.name()) => speed,
        _ => 1.0,
    }
}

/// Does breaking the block with this item drop anything?
pub fn can_harvest(block: &str, facts: &BlockFacts, tool: Option<&str>) -> bool {
    if !facts.requires_tool {
        return true;
    }
    match tool.and_then(tool_of) {
        Some((ToolKind::Shears, ..)) => block == "cobweb",
        Some((kind, level, _)) => facts.mineable.contains(&kind.name()) && level >= facts.min_tier,
        None => false,
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DigMods {
    pub efficiency: u8,
    pub haste: u8,
    /// Eyes in water without Aqua Affinity.
    pub underwater: bool,
    /// Not standing on the ground.
    pub airborne: bool,
}

/// Ticks to break `block` while holding `tool`; `Some(0)` is instant, `None` is unbreakable or unknown.
pub fn dig_ticks(block: &str, tool: Option<&str>, mods: DigMods) -> Option<u32> {
    let facts = Data::get().blocks.get(block)?;
    if facts.hardness < 0.0 {
        return None;
    }
    let mut speed = base_speed(block, facts, tool);
    if speed > 1.0 && mods.efficiency > 0 {
        speed += f32::from(mods.efficiency).powi(2) + 1.0;
    }
    speed *= 1.0 + 0.2 * f32::from(mods.haste);
    if mods.underwater {
        speed *= 0.2;
    }
    if mods.airborne {
        speed /= 5.0;
    }
    let divisor = if can_harvest(block, facts, tool) { 30.0 } else { 100.0 };
    let per_tick = speed / facts.hardness / divisor;
    Some(if per_tick >= 1.0 { 0 } else { (1.0 / per_tick - 1e-4).ceil() as u32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(block: &str, tool: Option<&str>) -> Option<u32> {
        dig_ticks(block, tool, DigMods::default())
    }

    #[test]
    fn known_dig_times() {
        assert_eq!(t("stone", None), Some(150)); // 7.5 s, no drop
        assert_eq!(t("stone", Some("wooden_pickaxe")), Some(23)); // 1.15 s
        assert_eq!(t("dirt", None), Some(15));
        assert_eq!(t("oak_log", None), Some(60));
        assert_eq!(t("obsidian", Some("diamond_pickaxe")), Some(188));
        assert_eq!(t("bedrock", Some("netherite_pickaxe")), None);
        assert_eq!(t("poppy", None), Some(0));
    }

    #[test]
    fn harvest_levels() {
        let d = Data::get();
        let ok = |b: &str, i: &str| can_harvest(b, &d.blocks[b], Some(i));
        assert!(!ok("iron_ore", "wooden_pickaxe") && ok("iron_ore", "stone_pickaxe"));
        assert!(!ok("diamond_ore", "stone_pickaxe") && ok("diamond_ore", "iron_pickaxe"));
        assert!(!ok("obsidian", "iron_pickaxe") && ok("obsidian", "diamond_pickaxe"));
        assert!(!ok("gold_ore", "golden_pickaxe") && !ok("stone", "wooden_shovel"));
    }
}
