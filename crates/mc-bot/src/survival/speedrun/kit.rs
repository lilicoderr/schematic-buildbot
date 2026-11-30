//! The minimal kit of a speedrun: stone tools come from `plan::early`; on top of that only an
//! iron pickaxe, two buckets (water for casting obsidian, one spare for lava or a clutch),
//! flint and steel and a shield. No diamonds and no iron armor: every ingot beyond these costs
//! about 10 s of smelting plus the ore, and the bot fights with a stone sword.

use crate::survival::plan::reserve::Reserve;
use std::collections::BTreeMap;

/// Lighter than the normal reserve: eight cooked meats cover the run (the Nether has no hunger
/// pressure beyond the walk), 64 blocks for bridges and cover, a few torches, no arrows (the bed
/// strike and the sword need none).
pub const RESERVE: Reserve = Reserve { food: 8, blocks: 64, torches: 4, arrows: 0 };

/// Iron ingots the kit costs: pickaxe 3, two buckets 6, flint and steel 1, shield 1.
pub const IRON_INGOTS: u32 = 11;

fn item(list: &[(&str, u32)]) -> BTreeMap<String, u32> {
    list.iter().map(|(n, c)| (n.to_string(), *c)).collect()
}

/// Cobblestone the cast-frame portal needs in the pack: its plan builds a platform around the
/// frame (about 270 blocks, see `nether::cast_frame`) and refuses to start with fewer. The
/// reserve's 64 blocks are not enough; the e2e mock found it.
pub const CAST_BLOCKS: u32 = 320;

/// Everything the kit holds at the end.
pub fn wanted() -> BTreeMap<String, u32> {
    item(&[("iron_pickaxe", 1), ("bucket", 2), ("flint_and_steel", 1), ("shield", 1), ("cobblestone", CAST_BLOCKS)])
}

/// Two stages: first what the portal needs (pickaxe, one bucket), then the rest. Each holds the
/// earlier one, so a short iron supply is spent in the order the run needs it.
pub fn stages() -> Vec<BTreeMap<String, u32>> {
    vec![item(&[("iron_pickaxe", 1), ("bucket", 1)]), wanted()]
}
