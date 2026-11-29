//! The last resort: closing the bot's own cell with blocks, roof included (spiders climb).

use super::fighter::Fighter;
use super::kit;
use crate::nav::{cell_feet, feet_cell, Cell};
use crate::survival::act::error::Result;
use crate::world::BlockPos;

/// The cells to fill around `c`, in an order in which each has a neighbour to be placed on:
/// the four sides at foot and head height, a step above one of them, then the roof.
pub fn shell(c: Cell) -> Vec<BlockPos> {
    let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    let mut out: Vec<BlockPos> =
        (0..2).flat_map(|dy| sides.iter().map(move |s| BlockPos::new(c.0 + s.0, c.1 + dy, c.2 + s.1))).collect();
    // the four corners at head height: a sight line along a diagonal slips between the sides
    for (dx, dz) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        out.push(BlockPos::new(c.0 + dx, c.1 + 1, c.2 + dz));
    }
    out.push(BlockPos::new(c.0 + 1, c.1 + 2, c.2));
    out.push(BlockPos::new(c.0, c.1 + 2, c.2));
    out
}

impl Fighter {
    pub fn wall_in(&mut self) -> Result<()> {
        self.lower_shield()?;
        let cell = feet_cell(self.body.feet);
        let centre = cell_feet(cell);
        self.hands.client.walk_to(centre.x, centre.z)?;
        let mut missing = 0;
        for at in shell(cell) {
            if self.hands.is_solid(at) {
                continue;
            }
            let Some(item) = kit::FILLERS.iter().copied().find(|f| self.hands.count_of(f) > 0) else { break };
            if let Err(e) = self.hands.place_block_within(item, at, super::kit::PLACE_WAIT) {
                self.hands.alive()?;
                missing += 1;
                self.placing_failed();
                if missing >= 2 {
                    // the server keeps refusing (a mob in the cell, no face): fight on instead
                    break;
                }
                if self.trace {
                    eprintln!("wall in: {e}");
                }
            } else {
                self.wall_blocks.push(at);
            }
        }
        self.stats.walled_in |= missing == 0;
        if let Some(weapon) = super::supply_live::sturdy_weapon(&self.hands) {
            self.hands.equip(weapon)?;
        }
        self.since_swing = 0;
        self.body = super::body::Body::at(self.hands.client.feet);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_closes_every_side_and_the_roof() {
        let s = shell((0, 64, 0));
        assert_eq!(s.len(), 14);
        assert_eq!(s.last(), Some(&BlockPos::new(0, 66, 0)));
        assert!(!s.contains(&BlockPos::new(0, 64, 0)) && !s.contains(&BlockPos::new(0, 65, 0)));
    }
}
