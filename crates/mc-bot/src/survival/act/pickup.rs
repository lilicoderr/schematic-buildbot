//! Collecting dropped items by walking to them.

use super::error::Result;
use super::session::Hands;
use crate::nav::{cell_feet, Cell};
use crate::world::Vec3;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// The server takes items inside the player's box grown by 1.0 sideways and 0.5 up and down:
/// per axis, the item's centre may be 0.3 + 1.0 + 0.125 away.
const SIDE: f64 = 1.425;
/// A freshly dropped item cannot be taken for 10 ticks.
const PICKUP_DELAY: Duration = Duration::from_millis(600);

/// Whether a player standing at `feet` touches an item at `item`, with `margin` to spare.
pub fn touches(feet: Vec3, item: Vec3, margin: f64) -> bool {
    let side = SIDE - margin;
    (item.x - feet.x).abs() < side && (item.z - feet.z).abs() < side && item.y > feet.y - 0.7 && item.y < feet.y + 2.3 - margin
}

impl Hands {
    /// Pick up drops of the `wanted` item ids (any if empty) within `radius`.
    /// Returns how many items the inventory gained of those ids.
    pub fn collect(&mut self, wanted: &[i32], radius: f64, limit: Duration) -> Result<i32> {
        let before = self.picked_up.len();
        let end = Instant::now() + limit;
        let mut skip: HashSet<i32> = HashSet::new();
        // give fresh drops time to appear and fall
        self.idle(PICKUP_DELAY)?;
        while Instant::now() < end {
            let near = self.drops.near(self.client.feet, radius, wanted);
            let Some(&id) = near.iter().find(|id| !skip.contains(id)) else { break };
            let Some(pos) = self.drops.items.get(&id).map(|d| d.pos) else { continue };
            // stand as close as the ground allows, loosest requirement last
            let mut reached = false;
            for margin in [0.9, 0.5, 0.15] {
                let goal = move |_: &Hands, c: Cell| touches(cell_feet(c), pos, margin);
                if self.walk_to_goal(&goal)? {
                    reached = true;
                    break;
                }
            }
            if reached {
                self.wait(Duration::from_millis(900), |h| !h.drops.items.contains_key(&id))?;
            }
            if self.drops.items.contains_key(&id) {
                skip.insert(id);
            }
        }
        self.idle(Duration::from_millis(250))?;
        let gained = self.picked_up[before..].iter().filter(|p| wanted.is_empty() || wanted.contains(&p.0));
        Ok(gained.map(|p| p.1).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickup_box() {
        let feet = Vec3::new(0.5, 64.0, 0.5);
        assert!(touches(feet, Vec3::new(1.8, 64.1, 0.5), 0.0));
        assert!(!touches(feet, Vec3::new(2.1, 64.1, 0.5), 0.0));
        assert!(!touches(feet, Vec3::new(0.5, 62.9, 0.5), 0.0));
        assert!(touches(feet, Vec3::new(0.5, 65.9, 0.5), 0.0));
    }
}
