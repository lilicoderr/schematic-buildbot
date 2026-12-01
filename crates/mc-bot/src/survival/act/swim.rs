//! Swimming along a planned route: the wet part of a walk, with breath kept.

use super::error::Result;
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
    /// plans again from where it stands, which may still be under water).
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
            match self.air {
                // the server's reading already has the ticks of this swim in it
                Some(reading) => air.air = reading,
                None => air.pass(self.head_under(self.cell()), ticks),
            }
            if air.low() && self.head_under(self.cell()) {
                // a soft stop: the walk ends here and the caller plans again (never walks on from here)
                self.come_up()?;
                return Ok(());
            }
        }
        if dry_from < route.len() - 1 {
            self.client.walk_cells(&route[dry_from..])?;
        }
        Ok(())
    }

    /// Rise through the water to where the head is in the air (never more than 40 blocks). `Ok(false)`:
    /// the head is still under water (no air above yet, or 40 blocks rose); the caller plans again from
    /// where the bot stands rather than treating it as surfaced.
    pub(crate) fn come_up(&mut self) -> Result<bool> {
        for _ in 0..40 {
            let block = |p: Cell| self.block_name(BlockPos::new(p.0, p.1, p.2));
            let Some(next) = rise_step(&block, self.cell()) else { break };
            self.client.swim_to(cell_feet(next))?;
            self.apply();
        }
        self.alive()?;
        Ok(!self.head_under(self.cell()))
    }
}

/// The cell the feet rise into from `c` while the head is under water; `None` once the head is in
/// the air (or under something that is not water).
fn rise_step(block: &dyn Fn(Cell) -> Option<&'static str>, c: Cell) -> Option<Cell> {
    let head = (c.0, c.1 + 1, c.2);
    (block(head) == Some("water")).then_some(head)
}

#[cfg(test)]
mod rise_tests {
    use super::*;

    /// Water from y 60 up to `top` in the column at x 0, z 0; air everywhere else.
    fn column(top: i32) -> impl Fn(Cell) -> Option<&'static str> {
        move |p: Cell| Some(if p.0 == 0 && p.2 == 0 && (60..=top).contains(&p.1) { "water" } else { "air" })
    }

    /// The loop of `come_up`: where the feet end, and whether the head is then in the air.
    fn rise(block: &dyn Fn(Cell) -> Option<&'static str>, mut c: Cell) -> (Cell, bool) {
        for _ in 0..40 {
            let Some(next) = rise_step(block, c) else { break };
            c = next;
        }
        (c, rise_step(block, c).is_none())
    }

    #[test]
    fn rises_to_the_air_above_a_short_column() {
        assert_eq!(rise(&column(65), (0, 60, 0)), ((0, 65, 0), true));
    }

    #[test]
    fn a_column_deeper_than_forty_blocks_is_a_soft_still_under_water() {
        let (feet, in_air) = rise(&column(200), (0, 60, 0));
        assert_eq!(feet, (0, 100, 0));
        assert!(!in_air, "the head is still under water");
    }
}
