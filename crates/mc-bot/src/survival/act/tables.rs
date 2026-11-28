//! Lookups into the generated 1.21.1 tables (docs/RE/inventory_dig.md).

pub use super::data_v767::*;

/// (item, default mining speed, rules of (block set index, speed, correct for drops)).
pub type ToolRow = (&'static str, f32, &'static [(usize, Option<f32>, Option<bool>)]);

/// (hardness, needs the correct tool to drop); `None` for a name that is not a block.
pub fn block_info(block: &str) -> Option<(f32, bool)> {
    let i = HARDNESS.binary_search_by_key(&block, |b| b.0).ok()?;
    Some((HARDNESS[i].1, HARDNESS[i].2))
}

fn lookup(table: &[(&str, u16)], item: &str) -> Option<u16> {
    table.iter().find(|t| t.0 == item).map(|t| t.1)
}

pub fn max_stack(item: &str) -> u16 {
    lookup(STACK_SIZES, item).unwrap_or(64)
}

pub fn max_damage(item: &str) -> Option<u16> {
    lookup(DURABILITY, item)
}

pub fn nutrition(item: &str) -> Option<u16> {
    lookup(FOODS, item)
}

pub fn tool(item: &str) -> Option<&'static ToolRow> {
    TOOLS.iter().find(|t| t.0 == item)
}

/// Mining speed of `item` on `block` (1.0 with a bare hand or a non-tool).
pub fn mining_speed(item: &str, block: &str) -> f32 {
    let Some((_, default, rules)) = tool(item) else { return 1.0 };
    let hit = rules.iter().find(|r| r.1.is_some() && BLOCK_SETS[r.0].contains(&block));
    hit.and_then(|r| r.1).unwrap_or(*default)
}

/// Whether `item` makes a tool-requiring `block` drop.
pub fn correct_for_drops(item: &str, block: &str) -> bool {
    let Some((_, _, rules)) = tool(item) else { return false };
    let hit = rules.iter().find(|r| r.2.is_some() && BLOCK_SETS[r.0].contains(&block));
    hit.and_then(|r| r.2).unwrap_or(false)
}
