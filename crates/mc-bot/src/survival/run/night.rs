//! The night policy: a bot with little armor does not walk the surface in the dark. Before dusk
//! it digs into a hillside (a 1x2 tunnel closed behind it) or, on flat ground, walls and roofs
//! itself in, eats, and waits for dawn. Also used right after a respawn at night.

use super::body::{soft, Body, Fail, Res};
use super::care::shelter_wanted;
use super::ctx::{Run, SCAFFOLD};
use super::ground::{carries, falls, liquid, passable};
use crate::nav::Cell;
use crate::world::BlockPos;

const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// Rests of two seconds before the wait is given up (a night is about 290 of them).
const WAIT_ROUNDS: u32 = 600;
/// Blocks a free-standing hut takes: 4 sides at two heights, two on top.
const HUT_BLOCKS: u32 = 10;

impl<B: Body> Run<B> {
    fn block_count(&self) -> u32 {
        let inv = self.body.carried();
        SCAFFOLD.iter().filter_map(|s| inv.items.get(*s)).sum()
    }

    fn solid_cell(&self, c: Cell) -> bool {
        self.body.block(BlockPos::new(c.0, c.1, c.2)).is_some_and(|n| !passable(n) && !liquid(n) && !falls(n))
    }

    /// A side where the ground rises: two cells to dig, solid roof, end and sides around them.
    fn hillside(&self, f: Cell) -> Option<(i32, i32)> {
        SIDES.iter().copied().find(|&(dx, dz)| {
            let at = |k: i32, dy: i32| (f.0 + dx * k, f.1 + dy, f.2 + dz * k);
            let floor = self.body.block(BlockPos::new(f.0 + dx, f.1 - 1, f.2 + dz)).is_some_and(carries);
            let diggable = |c: Cell| self.body.block(BlockPos::new(c.0, c.1, c.2)).is_some_and(|n| !passable(n) && super::ground::natural(n) && !n.ends_with("_log"));
            let flanks = [(-dz, dx), (dz, -dx)].iter().all(|&(px, pz)| (0..2).all(|dy| self.solid_cell((f.0 + dx + px, f.1 + dy, f.2 + dz + pz))));
            floor && diggable(at(1, 0)) && diggable(at(1, 1)) && self.solid_cell(at(1, 2)) && self.solid_cell(at(2, 0)) && self.solid_cell(at(2, 1)) && flanks
        })
    }

    fn dig_into_hill(&mut self, (dx, dz): (i32, i32)) -> Res<[BlockPos; 2]> {
        let f = self.body.feet();
        for dy in 0..2 {
            self.body.dig(BlockPos::new(f.0 + dx, f.1 + dy, f.2 + dz))?;
        }
        self.body.step((f.0 + dx, f.1, f.2 + dz))?;
        self.body.wall_off(f)?;
        Ok([BlockPos::new(f.0, f.1, f.2), BlockPos::new(f.0, f.1 + 1, f.2)])
    }

    /// Four walls at foot and head height, then the roof laid on top of a wall first.
    fn build_hut(&mut self) -> Res<[BlockPos; 2]> {
        if self.block_count() < HUT_BLOCKS {
            return soft("not enough blocks for a hut");
        }
        let f = self.body.feet();
        for (dx, dz) in SIDES {
            self.body.wall_off((f.0 + dx * 2, f.1, f.2 + dz * 2))?;
        }
        let item = SCAFFOLD.iter().copied().find(|s| self.body.count(s) > 0).ok_or_else(|| Fail::Soft("no block".into()))?;
        self.body.place_at(item, BlockPos::new(f.0 + 1, f.1 + 2, f.2))?;
        self.body.place_at(item, BlockPos::new(f.0, f.1 + 2, f.2))?;
        Ok([BlockPos::new(f.0 + 1, f.1, f.2), BlockPos::new(f.0 + 1, f.1 + 1, f.2)])
    }

    /// Get into a shelter at the spot, whichever kind fits.
    pub(super) fn dig_in(&mut self) -> Res<[BlockPos; 2]> {
        let f = self.body.feet();
        if let Some(side) = self.hillside(f) {
            if self.block_count() >= 2 {
                match self.dig_into_hill(side) {
                    Ok(door) => return Ok(door),
                    Err(Fail::Soft(_)) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        self.build_hut()
    }

    /// Dusk or night with little armor: shelter and wait for dawn. Called between rounds and
    /// after a respawn. `Ok` also when it cannot (no blocks): the normal loop goes on then.
    pub(super) fn mind_night(&mut self) -> Res<()> {
        let Some(time) = self.body.day_time() else { return Ok(()) };
        if !shelter_wanted(time, self.body.armor_points()) || self.underground() {
            return Ok(());
        }
        let night = time.div_euclid(24000);
        if self.shelter_failed == Some(night) {
            return Ok(());
        }
        self.say(format!("dusk (time {}), armor {}: sheltering until dawn", time.rem_euclid(24000), self.body.armor_points()));
        let _ = self.eat_up();
        let door = match self.dig_in() {
            Ok(door) => door,
            Err(e) => match e {
                Fail::Soft(why) => {
                    self.say(format!("no shelter possible: {why}"));
                    self.shelter_failed = Some(night);
                    return Ok(());
                }
                other => return Err(other),
            },
        };
        if self.body.count("torch") > 0 {
            let _ = self.body.place_nearby("torch");
        }
        for _ in 0..WAIT_ROUNDS {
            if !self.body.day_time().is_some_and(|t| shelter_wanted(t, self.body.armor_points())) {
                break;
            }
            self.upkeep()?;
            if self.body.food() <= 14 {
                let _ = self.eat_up();
            }
            self.body.rest(2000)?;
        }
        for p in door {
            match self.body.dig(p) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        self.say("dawn: back to work");
        Ok(())
    }
}
