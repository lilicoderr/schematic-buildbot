//! How long breaking a block takes, by the server's rule without enchantments or effects
//! (docs/RE/inventory_dig.md): progress per tick = speed / hardness / (30 if drops else 100).

use super::tables;

/// The footing and fluid conditions that slow digging down.
#[derive(Debug, Clone, Copy)]
pub struct Stance {
    pub on_ground: bool,
    pub eyes_in_water: bool,
}

pub const FIRM: Stance = Stance { on_ground: true, eyes_in_water: false };

/// Whether breaking `block` with `held` gives its drops (`held` is "air" for a bare hand).
pub fn harvests(held: &str, block: &str) -> bool {
    tables::block_info(block).is_some_and(|(_, needs)| !needs || tables::correct_for_drops(held, block))
}

/// Damage done per tick as a fraction of the block; `None` for unbreakable or unknown blocks.
pub fn progress_per_tick(held: &str, block: &str, stance: Stance) -> Option<f32> {
    let (hardness, _) = tables::block_info(block)?;
    if hardness < 0.0 {
        return None;
    }
    let mut speed = tables::mining_speed(held, block);
    if stance.eyes_in_water {
        speed *= 0.2;
    }
    if !stance.on_ground {
        speed /= 5.0;
    }
    let divisor = if harvests(held, block) { 30.0 } else { 100.0 };
    Some(if hardness == 0.0 { f32::INFINITY } else { speed / hardness / divisor })
}

/// Client ticks between "start" and "stop"; 0 means the block breaks on "start" alone.
/// The server accepts a "stop" from 70% progress, so full progress leaves a safety margin.
pub fn ticks_to_break(held: &str, block: &str, stance: Stance) -> Option<u32> {
    let p = progress_per_tick(held, block, stance)?;
    if p >= 1.0 {
        return Some(0);
    }
    // tolerate float noise so that an exact multiple is not rounded up
    Some((1.0 / p - 1e-3).ceil() as u32)
}

/// The best item among `candidates` for `block`: drops first, then speed, then not wearing
/// a tool for nothing. Returns the index into `candidates`; "air" stands for a bare hand.
pub fn best_tool(candidates: &[&str], block: &str) -> Option<usize> {
    let score = |held: &str| {
        let speed = progress_per_tick(held, block, FIRM).unwrap_or(0.0);
        (harvests(held, block), speed, tables::max_damage(held).is_none())
    };
    (0..candidates.len()).reduce(|best, i| {
        let (a, b) = (score(candidates[i]), score(candidates[best]));
        if a.partial_cmp(&b) == Some(std::cmp::Ordering::Greater) {
            i
        } else {
            best
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_break_times() {
        // log by hand: 3 s; stone with a wooden pickaxe: 1.15 s; by hand: 7.5 s
        assert_eq!(ticks_to_break("air", "oak_log", FIRM), Some(60));
        assert_eq!(ticks_to_break("wooden_axe", "oak_log", FIRM), Some(30));
        assert_eq!(ticks_to_break("wooden_pickaxe", "stone", FIRM), Some(23));
        assert_eq!(ticks_to_break("stone_pickaxe", "stone", FIRM), Some(12));
        assert_eq!(ticks_to_break("air", "stone", FIRM), Some(150));
        assert_eq!(ticks_to_break("air", "short_grass", FIRM), Some(0));
        assert_eq!(ticks_to_break("air", "bedrock", FIRM), None);
        assert_eq!(ticks_to_break("air", "oak_log", Stance { on_ground: false, eyes_in_water: false }), Some(300));
    }

    #[test]
    fn drops_need_the_right_tier() {
        assert!(harvests("air", "oak_log") && harvests("air", "dirt"));
        assert!(!harvests("air", "stone") && harvests("wooden_pickaxe", "stone"));
        assert!(!harvests("wooden_pickaxe", "iron_ore") && harvests("stone_pickaxe", "iron_ore"));
        assert!(!harvests("stone_axe", "stone"));
    }

    #[test]
    fn picks_the_tool_that_drops_and_spares_tools() {
        assert_eq!(best_tool(&["air", "wooden_pickaxe", "stone_pickaxe"], "stone"), Some(2));
        assert_eq!(best_tool(&["wooden_pickaxe", "air"], "dirt"), Some(1));
        assert_eq!(best_tool(&[], "dirt"), None);
    }
}
