//! Getting a bow before a fight: pick up bow, arrows and their ingredients lying nearby (a
//! skeleton's drops), then craft what is missing at a crafting table, placing one if needed.

use super::kit;
use crate::nav::cell_feet;
use crate::survival::act::error::Result;
use crate::survival::act::Hands;
use crate::world::{BlockPos, Vec3};
use std::time::Duration;

const WANT_ARROWS: i32 = 16;
const ITEMS: [&str; 6] = ["bow", "arrow", "string", "stick", "flint", "feather"];

/// Whether the inventory could make a bow or arrows with what it carries.
pub fn can_craft(h: &Hands) -> bool {
    let bow = h.count_of("bow") == 0 && h.count_of("stick") >= 3 && h.count_of("string") >= 3;
    let arrows = kit::arrows(h) < WANT_ARROWS && h.count_of("flint") > 0 && h.count_of("feather") > 0 && h.count_of("stick") > 0;
    bow || arrows
}

pub fn armed(h: &Hands) -> bool {
    h.count_of("bow") > 0 && kit::arrows(h) >= WANT_ARROWS / 2
}

/// A crafting table within reach of `radius`, or one placed next to the bot from carried items.
fn table(h: &mut Hands, radius: i32) -> Result<Option<BlockPos>> {
    if let Some(t) = h.find_blocks(&["crafting_table"], radius, 1).first() {
        return Ok(Some(*t));
    }
    if h.count_of("crafting_table") == 0 && h.count_of("oak_planks") >= 4 {
        h.craft_inventory(&[&["oak_planks", "oak_planks"], &["oak_planks", "oak_planks"]], "crafting_table", 1)?;
    }
    if h.count_of("crafting_table") == 0 {
        return Ok(None);
    }
    let (x, y, z) = h.cell();
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let at = BlockPos::new(x + dx, y, z + dz);
        if h.place_block("crafting_table", at).is_ok() {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// Collect nearby drops, then craft a bow and arrows when the ingredients are there. Returns
/// the names of what was made. A missing table or ingredients is not an error: the fight goes on
/// with the sword.
pub fn stock_bow(h: &mut Hands) -> Result<Vec<&'static str>> {
    if armed(h) {
        return Ok(Vec::new());
    }
    let wanted: Vec<i32> = ITEMS.iter().filter_map(|n| h.item_id(n).ok()).collect();
    h.collect(&wanted, 12.0, Duration::from_secs(8))?;
    if !can_craft(h) {
        return Ok(Vec::new());
    }
    let Some(t) = table(h, 24)? else { return Ok(Vec::new()) };
    let at = Vec3::new(f64::from(t.x) + 0.5, f64::from(t.y), f64::from(t.z) + 0.5);
    h.walk_to_goal(&move |_: &Hands, c| cell_feet(c).horiz_dist(at) < 3.0 && (cell_feet(c).y - at.y).abs() < 2.0)?;
    kit::craft_bow(h, t)
}
