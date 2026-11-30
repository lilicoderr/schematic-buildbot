//! What the bot wears and holds, read from and changed in the server's inventory.

use super::gear::{armor_piece, armor_stats as stats_of, best_weapon, weapon_stats};
use super::threat::Strength;
use crate::survival::act::click::Click;
use crate::survival::act::error::Result;
use crate::survival::act::inventory::HOTBAR_START;
use crate::survival::act::Hands;

const OFF_HAND: usize = 45;
/// Blocks used to close a gap or wall in.
pub const FILLERS: [&str; 4] = ["cobblestone", "dirt", "cobbled_deepslate", "netherrack"];

pub fn name_at(h: &Hands, slot: usize) -> Option<&'static str> {
    h.inv.player.slots.get(slot).copied().flatten().map(|s| h.item_name(s.item))
}

/// Names in the main inventory and hotbar.
pub fn carried(h: &Hands) -> Vec<&'static str> {
    (9..45).filter_map(|i| name_at(h, i)).collect()
}

pub fn held(h: &Hands) -> Option<&'static str> {
    name_at(h, HOTBAR_START + h.inv.selected)
}

pub fn has_shield(h: &Hands) -> bool {
    name_at(h, OFF_HAND) == Some("shield")
}

pub fn armor_points(h: &Hands) -> u32 {
    (5..9).filter_map(|i| name_at(h, i)).filter_map(armor_piece).map(|a| a.1).sum()
}

/// (defence points, toughness) of what is worn, read from inventory slots 5..=8.
pub fn armor_stats(h: &Hands) -> (f64, f64) {
    stats_of((5..9).filter_map(|i| name_at(h, i)))
}

/// How long a fight waits for the server to confirm a placed block (a local round trip is a few
/// ticks; a refusal must not freeze the bot for seconds).
pub const PLACE_WAIT: std::time::Duration = std::time::Duration::from_millis(250);

pub fn blocks(h: &Hands) -> i32 {
    FILLERS.iter().map(|f| h.count_of(f)).sum()
}

pub fn strength(h: &Hands) -> Strength {
    let weapon = best_weapon(&carried(h), true).and_then(weapon_stats).map_or(1.0, |w| w.0);
    Strength { weapon_damage: weapon, armor_points: armor_points(h), shield: has_shield(h), health: h.vitals.health, food: h.vitals.food }
}

/// Put on the best armour, hold the shield in the off hand and the best weapon in the main hand.
pub fn equip_all(h: &mut Hands) -> Result<()> {
    for slot in 5..9 {
        let worn = name_at(h, slot).and_then(armor_piece).map_or(0, |a| a.1);
        let better = (9..45)
            .filter_map(|i| name_at(h, i).and_then(armor_piece).map(|a| (i, a)))
            .filter(|(_, a)| a.0 == slot && a.1 > worn)
            .max_by_key(|(_, a)| a.1);
        if let Some((from, _)) = better {
            h.click(from, Click::Left)?;
            h.click(slot, Click::Left)?;
            if worn > 0 {
                h.click(from, Click::Left)?;
            }
        }
    }
    if !has_shield(h) {
        if let Some(from) = (9..45).find(|&i| name_at(h, i) == Some("shield")) {
            h.click(from, Click::Swap(40))?;
        }
    }
    if let Some(weapon) = super::supply_live::sturdy_weapon(h) {
        h.equip(weapon)?;
    }
    Ok(())
}

/// Arrows of any kind in the inventory.
pub fn arrows(h: &Hands) -> i32 {
    ["arrow", "spectral_arrow", "tipped_arrow"].iter().map(|a| h.count_of(a)).sum()
}

/// The bow side of the view: a bow and arrows carried, the draw so far, the bow in hand.
pub fn bow(h: &Hands, drawn: i32) -> super::view::Bow {
    super::view::Bow { have: h.count_of("bow") > 0 || held(h) == Some("bow"), arrows: arrows(h), drawn, in_hand: held(h) == Some("bow") }
}

/// Craft a bow (3 sticks, 3 string) and 16 arrows (flint, stick, feather) at a crafting table
/// when the ingredients are carried. Returns what was made.
pub fn craft_bow(h: &mut Hands, table: crate::world::BlockPos) -> Result<Vec<&'static str>> {
    let mut made = Vec::new();
    if h.count_of("bow") == 0 && h.count_of("stick") >= 3 && h.count_of("string") >= 3 {
        h.craft_table(table, &[&["", "stick", "string"], &["stick", "", "string"], &["", "stick", "string"]], "bow", 1)?;
        made.push("bow");
    }
    let sets = h.count_of("flint").min(h.count_of("feather")).min(h.count_of("stick")).min(4);
    if arrows(h) < 16 && sets > 0 {
        h.craft_table(table, &[&["flint"], &["stick"], &["feather"]], "arrow", sets)?;
        made.push("arrow");
    }
    Ok(made)
}
