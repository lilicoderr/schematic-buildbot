//! Carry a crafting table or furnace along, or leave it and make a new one? Seconds on both
//! sides; walking is 4.3 blocks per second.

const WALK: f64 = 4.3;
/// Breaking a table or furnace and picking it up.
const BREAK_AND_PICK_UP: f64 = 2.5;

/// Seconds to make a new one where it is needed: a log, planks and the table; eight stones and
/// the furnace (a furnace needs a pickaxe).
pub fn rebuild_secs(name: &str) -> f64 {
    match name {
        "crafting_table" => 6.0,
        "furnace" => 8.0,
        _ => f64::INFINITY,
    }
}

/// Is walking `distance` blocks back and picking the station up cheaper than making another?
pub fn worth_reclaiming(name: &str, distance: i32) -> bool {
    rebuild_secs(name).is_finite() && f64::from(distance.max(0)) / WALK * 2.0 + BREAK_AND_PICK_UP < rebuild_secs(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_stations_are_taken_far_ones_are_left() {
        assert!(worth_reclaiming("crafting_table", 0) && worth_reclaiming("crafting_table", 6));
        assert!(!worth_reclaiming("crafting_table", 12));
        assert!(worth_reclaiming("furnace", 10) && !worth_reclaiming("furnace", 20));
        assert!(!worth_reclaiming("chest", 0), "other stations are never taken");
    }
}
