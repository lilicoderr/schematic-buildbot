//! Swimming along a planned route: the wet part of a walk, with breath kept.

use super::error::{fail, Result};
use super::session::Hands;
use crate::nav::{cell_feet, Cell};
use crate::swim::Breath;
use crate::world::BlockPos;

impl Hands {
    pub(super) fn is_water(&self, c: Cell) -> bool {
        self.block_name(BlockPos::new(c.0, c.1, c.2)) == Some("water")
    }

    /// Water over the head at `c`.
    fn head_under(&self, c: Cell) -> bool {
        self.is_water((c.0, c.1 + 1, c.2))
    }

    /// Walk a route whose cells may be water: dry stretches on foot, wet pairs by swimming. When
    /// the breath gets low under water the bot goes straight up and stops there (the caller
    /// plans again from the surface).
    pub(super) fn walk_wet(&mut self, route: &[Cell]) -> Result<()> {
        let mut air = Breath::default();
        let mut dry_from = 0;
        for i in 0..route.len().saturating_sub(1) {
            let (a, b) = (route[i], route[i + 1]);
            if !(self.is_water(a) || self.is_water(b)) {
                continue;
            }
            if dry_from < i {
                self.client.walk_cells(&route[dry_from..=i])?;
            }
            dry_from = i + 1;
            let target = cell_feet(b);
            let ticks = self.client.swim_to(target)?;
            self.apply();
            self.alive()?;
            air.pass(self.head_under(self.cell()), ticks);
            if air.low() && self.head_under(self.cell()) {
                return self.come_up();
            }
        }
        if dry_from < route.len() - 1 {
            self.client.walk_cells(&route[dry_from..])?;
        }
        Ok(())
    }

    /// Rise through the water to where the head is in the air (never more than 40 blocks).
    pub(crate) fn come_up(&mut self) -> Result<()> {
        for _ in 0..40 {
            let c = self.cell();
            if !self.head_under(c) {
                break;
            }
            let above = (c.0, c.1 + 1, c.2);
            let free = |p: Cell| {
                self.block_name(BlockPos::new(p.0, p.1, p.2))
                    .is_some_and(|n| n == "water" || super::terrain::is_passable(n))
            };
            if !free(above) {
                break;
            }
            self.client.swim_to(cell_feet(above))?;
            self.apply();
        }
        self.alive()?;
        // still under water (no air above, or 40 blocks rose): the caller must not walk on as if safe
        if self.head_under(self.cell()) {
            return fail("could not rise out of the water");
        }
        Ok(())
    }
}
