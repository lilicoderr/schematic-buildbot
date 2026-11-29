//! The bed strike on the perched dragon (see `speedrun::bed` for the safety rules): a bed is put
//! down beside the head, a wall of blocks goes up between it and the bot, and the bot clicks the
//! bed from `STAND` blocks away (inside the 4.5 reach). Only after the crystals are gone, with
//! the dragon sitting; every tick the rules of `bed::decide` are asked again.
//! **Not live-tested.** The wall is one block high so the click still sees the bed over it.

use super::dragon::{phase, Phase};
use super::{EndAct, Obs};
use crate::survival::combat::grid::Grid;
use crate::survival::speedrun::bed::{decide, Situation, Strike};
use crate::world::{BlockPos, Vec3};

/// Distance from the bot to the bed's block (within the 4.5 block reach).
pub const STAND: i32 = 4;
/// The blast must be able to reach the head: bed to head distance for a click.
pub const STRIKE_RANGE: f64 = 5.0;

#[derive(Debug, Clone, Copy)]
struct Layout {
    bed: BlockPos,
    /// The unit step from the bed toward the bot (one axis).
    axis: (i32, i32),
}

impl Layout {
    fn stand(&self) -> Vec3 {
        Vec3::new(f64::from(self.bed.x + self.axis.0 * STAND) + 0.5, f64::from(self.bed.y), f64::from(self.bed.z + self.axis.1 * STAND) + 0.5)
    }
    /// The wall: three wide, one high, halfway between bed and bot.
    fn wall(&self) -> [BlockPos; 3] {
        let (cx, cz) = (self.bed.x + self.axis.0 * STAND / 2, self.bed.z + self.axis.1 * STAND / 2);
        let side = (self.axis.1.abs(), self.axis.0.abs());
        [-1, 0, 1].map(|k| BlockPos::new(cx + side.0 * k, self.bed.y, cz + side.1 * k))
    }
}

#[derive(Debug, Default)]
pub struct BedStrike {
    layout: Option<Layout>,
    /// A bed lies at the layout's cell.
    placed: bool,
    pub used: u32,
    done: bool,
}

/// Full cubes met on the line from `from` to `to`, counted per cell (sampled every 0.2).
pub fn cover_on(grid: &dyn Grid, from: Vec3, to: Vec3) -> u32 {
    let n = (from.dist(to) / 0.2).ceil().max(1.0) as i32;
    let mut seen: Vec<BlockPos> = Vec::new();
    for i in 1..n {
        let f = f64::from(i) / f64::from(n);
        let c = BlockPos::new((from.x + (to.x - from.x) * f).floor() as i32, (from.y + (to.y - from.y) * f).floor() as i32, (from.z + (to.z - from.z) * f).floor() as i32);
        if grid.kind(c).is_solid() && !seen.contains(&c) {
            seen.push(c);
        }
    }
    seen.len() as u32
}

/// The ground under a column: the first solid cell going down from `y`.
fn ground_y(grid: &dyn Grid, x: i32, y: i32, z: i32) -> Option<i32> {
    (y - 12..=y).rev().find(|&g| grid.kind(BlockPos::new(x, g, z)).is_solid())
}

impl BedStrike {
    pub fn finished(&self) -> bool {
        self.done
    }

    /// The bed lies beside the head, on the side the bot is on.
    fn lay_out(grid: &dyn Grid, head: Vec3, feet: Vec3) -> Option<Layout> {
        let (hx, hz) = (head.x.floor() as i32, head.z.floor() as i32);
        let (dx, dz) = (feet.x - head.x, feet.z - head.z);
        let axis = if dx.abs() >= dz.abs() { (if dx >= 0.0 { 1 } else { -1 }, 0) } else { (0, if dz >= 0.0 { 1 } else { -1 }) };
        let (x, z) = (hx + axis.0, hz + axis.1);
        let g = ground_y(grid, x, head.y.floor() as i32, z)?;
        Some(Layout { bed: BlockPos::new(x, g + 1, z), axis })
    }

    /// The act of this tick, or `None` to leave the tick to the sword and the bow.
    pub fn step(&mut self, o: &Obs, beds: i32) -> Option<EndAct> {
        if self.done {
            return None;
        }
        let d = o.dragon?;
        let perched = phase(&d, o.feet) == Phase::Perched;
        if (!perched && !self.placed) || !o.crystals.is_empty() || !o.on_ground || !o.enders.is_empty() {
            return None;
        }
        if o.health < crate::survival::speedrun::bed::MIN_HEALTH || (beds == 0 && !self.placed) {
            self.done = true;
            return None;
        }
        let lay = match self.layout {
            Some(l) => l,
            None => {
                let l = Self::lay_out(o.grid, d.head, o.feet)?;
                self.layout = Some(l);
                l
            }
        };
        let stand = lay.stand();
        let wall = lay.wall();
        let bed_c = lay.bed.center();
        // on the island floor only (a tower top is the fight's own business), and close enough to
        // be inside the reach of the bed
        if (o.feet.y - f64::from(lay.bed.y)).abs() > 0.6 {
            return None;
        }
        let at_stand = o.feet.horiz_dist(stand) <= 0.25;
        let cover = if at_stand { cover_on(o.grid, bed_c, Vec3::new(o.feet.x, o.feet.y + 0.2, o.feet.z)).min(cover_on(o.grid, bed_c, Vec3::new(o.feet.x, o.feet.y + 0.9, o.feet.z))) } else { 0 };
        let s = Situation {
            health: o.health,
            beds: beds as u32 + u32::from(self.placed),
            distance: o.feet.horiz_dist(bed_c),
            cover,
            dragon_perched: perched,
            in_end: true,
            crystal_near_bed: o.crystals.iter().any(|c| c.pos.dist(bed_c) < 6.0),
        };
        if let Strike::Abort(_) = decide(&s) {
            self.done = true;
            return None;
        }
        if !at_stand {
            return Some(EndAct::Walk { to: super::route::next_step(o.grid, o.feet, stand) });
        }
        if !self.placed {
            self.placed = true;
            return Some(EndAct::PlaceBed { at: lay.bed });
        }
        if let Some(w) = wall.iter().find(|w| !o.grid.kind(**w).is_solid()) {
            return if o.blocks > 0 { Some(EndAct::Place { at: *w }) } else { self.give_up() };
        }
        if decide(&s) == Strike::Go && d.head.dist(bed_c) <= STRIKE_RANGE {
            self.placed = false;
            self.used += 1;
            return Some(EndAct::UseBed { at: lay.bed });
        }
        None
    }

    fn give_up(&mut self) -> Option<EndAct> {
        self.done = true;
        None
    }
}
