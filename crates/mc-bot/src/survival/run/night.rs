//! The night policy: a bot with little armor does not walk the surface in the dark. Before dusk
//! it digs into a hillside (a 1x2 tunnel closed behind it) or, on flat ground, walls and roofs
//! itself in, eats, and waits for dawn. Also used right after a respawn at night.

use super::body::{soft, Body, Fail, Res};
use super::care::shelter_wanted;
use super::ctx::{Run, SCAFFOLD};
use super::ground::{carries, falls, liquid, passable};
use crate::nav::Cell;
use crate::survival::nether::dimension::Dim;
use crate::world::BlockPos;

const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// Rests of two seconds before the wait is given up (a night is about 290 of them).
const WAIT_ROUNDS: u32 = 600;
/// Work rounds and rests together: the loop always ends.
const MAX_TURNS: u32 = 4000;
/// Blocks a free-standing hut takes: 4 sides at two heights, two on top.
const HUT_BLOCKS: u32 = 10;
/// A hut of two cells: 6 sides at two heights, three on top, and the door.
const WIDE_HUT_BLOCKS: u32 = 15;

/// A made shelter: the cells of its door and the way the ground rises (where a tunnel may go on).
pub(super) struct Shelter {
    pub door: [BlockPos; 2],
    pub dir: Option<(i32, i32)>,
}

impl<B: Body> Run<B> {
    fn block_count(&self) -> u32 {
        let inv = self.body.carried();
        SCAFFOLD.iter().filter_map(|s| inv.items.get(*s)).sum()
    }

    fn solid_cell(&self, c: Cell) -> bool {
        self.body.block(BlockPos::new(c.0, c.1, c.2)).is_some_and(|n| !passable(n) && !liquid(n) && !falls(n))
    }

    /// A side where the ground rises: `depth` cells to dig (two high), solid roof, end and sides
    /// around them.
    fn hillside(&self, f: Cell, depth: i32) -> Option<(i32, i32)> {
        SIDES.iter().copied().find(|&(dx, dz)| {
            let at = |k: i32, dy: i32| (f.0 + dx * k, f.1 + dy, f.2 + dz * k);
            let floor = (1..=depth).all(|k| self.body.block(BlockPos::new(f.0 + dx * k, f.1 - 1, f.2 + dz * k)).is_some_and(carries));
            let diggable = |c: Cell| self.body.block(BlockPos::new(c.0, c.1, c.2)).is_some_and(|n| !passable(n) && super::ground::natural(n) && !n.ends_with("_log"));
            let flanks = [(-dz, dx), (dz, -dx)].iter().all(|&(px, pz)| (1..=depth).all(|k| (0..2).all(|dy| self.solid_cell((f.0 + dx * k + px, f.1 + dy, f.2 + dz * k + pz)))));
            let dug = (1..=depth).all(|k| diggable(at(k, 0)) && diggable(at(k, 1)) && self.solid_cell(at(k, 2)));
            floor && dug && self.solid_cell(at(depth + 1, 0)) && self.solid_cell(at(depth + 1, 1)) && flanks
        })
    }

    fn dig_into_hill(&mut self, (dx, dz): (i32, i32), depth: i32) -> Res<[BlockPos; 2]> {
        let f = self.body.feet();
        for k in 1..=depth {
            for dy in 0..2 {
                self.body.dig(BlockPos::new(f.0 + dx * k, f.1 + dy, f.2 + dz * k))?;
            }
        }
        self.body.step((f.0 + dx, f.1, f.2 + dz))?;
        self.body.wall_off(f)?;
        Ok([BlockPos::new(f.0, f.1, f.2), BlockPos::new(f.0, f.1 + 1, f.2)])
    }

    /// Four walls at foot and head height, then the roof laid on top of a wall first. With a
    /// torch to place the hut is one cell longer (the torch needs a free spot to stand in).
    pub(super) fn build_hut(&mut self) -> Res<Shelter> {
        if self.body.count("torch") > 0 && self.block_count() >= WIDE_HUT_BLOCKS {
            return self.build_wide_hut();
        }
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
        Ok(Shelter { door: [BlockPos::new(f.0 + 1, f.1, f.2), BlockPos::new(f.0 + 1, f.1 + 1, f.2)], dir: None })
    }

    /// The hut of two cells (west to east): walls round both, the east wall is the door.
    fn build_wide_hut(&mut self) -> Res<Shelter> {
        let f = self.body.feet();
        let e = (f.0 + 1, f.1, f.2);
        for (dx, dz) in [(-1, 0), (0, 1), (0, -1)] {
            self.body.wall_off((f.0 + dx * 2, f.1, f.2 + dz * 2))?;
        }
        self.body.step(e)?;
        for (dx, dz) in [(1, 0), (0, 1), (0, -1)] {
            self.body.wall_off((e.0 + dx * 2, e.1, e.2 + dz * 2))?;
        }
        let item = SCAFFOLD.iter().copied().find(|s| self.body.count(s) > 0).ok_or_else(|| Fail::Soft("no block".into()))?;
        for x in [e.0 + 1, e.0, f.0] {
            self.body.place_at(item, BlockPos::new(x, f.1 + 2, f.2))?;
        }
        self.body.step(f)?;
        Ok(Shelter { door: [BlockPos::new(e.0 + 1, f.1, f.2), BlockPos::new(e.0 + 1, f.1 + 1, f.2)], dir: Some((1, 0)) })
    }

    /// Get into a shelter at the spot, whichever kind fits (a hillside one cell deeper when a
    /// torch is carried, so that it can be placed).
    pub(super) fn dig_in(&mut self) -> Res<Shelter> {
        let f = self.body.feet();
        let depths: &[i32] = if self.body.count("torch") > 0 { &[2, 1] } else { &[1] };
        for &depth in depths {
            let Some(side) = self.hillside(f, depth) else { continue };
            if self.block_count() < 2 {
                break;
            }
            match self.dig_into_hill(side, depth) {
                Ok(door) => return Ok(Shelter { door, dir: Some(side) }),
                Err(Fail::Soft(_)) => break,
                Err(e) => return Err(e),
            }
        }
        self.build_hut()
    }

    /// Dusk or night with little armor: shelter and wait for dawn. Called between rounds and
    /// after a respawn. `Ok` also when it cannot (no blocks): the normal loop goes on then.
    pub(super) fn mind_night(&mut self) -> Res<()> {
        // the clock keeps running in the Nether and the End, but there is no night to hide from
        if matches!(self.body.dimension(), Some(Dim::Nether | Dim::End)) {
            return Ok(());
        }
        let Some(time) = self.body.day_time() else { return Ok(()) };
        if !shelter_wanted(time, self.body.armor_points()) || self.underground() {
            return Ok(());
        }
        let night = time.div_euclid(24000);
        if self.shelter_failed == Some(night) {
            return Ok(());
        }
        // a bed carried at dusk, before it can be slept in: wait for it rather than dig in, so the
        // bed is still tried this night (the bot works on until then)
        if self.body.dimension() == Some(Dim::Overworld)
            && time.rem_euclid(24000) < super::night_bed::SLEEPABLE.start
            && self.carried_bed().is_some()
        {
            return Ok(());
        }
        if self.bed_tried != Some(night) && self.sleep_through()? {
            self.say("dawn: slept through the night in a bed");
            return Ok(());
        }
        self.say(format!("dusk (time {}), armor {}: sheltering until dawn", time.rem_euclid(24000), self.body.armor_points()));
        let _ = self.eat_up();
        let shelter = match self.dig_in() {
            Ok(shelter) => shelter,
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
            if let Ok(p) = self.body.place_nearby("torch") {
                self.state.placed.insert((p.x, p.y, p.z));
            }
        }
        let mut tunnel = super::night_mine::Tunnel::start(self.body.feet(), shelter.dir);
        let (mut rests, mut turns) = (0, 0);
        while rests < WAIT_ROUNDS && turns < MAX_TURNS {
            turns += 1;
            if !self.body.day_time().is_some_and(|t| shelter_wanted(t, self.body.armor_points())) {
                break;
            }
            self.upkeep()?;
            if self.body.food() <= 14 {
                let _ = self.eat_up();
            }
            // safe work inside the sealed area first; resting only when there is none
            if self.night_round(&mut tunnel)? {
                continue;
            }
            self.body.rest(2000)?;
            rests += 1;
        }
        self.climb_out(&tunnel)?;
        for p in shelter.door {
            match self.body.dig(p) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        self.say("dawn: back to work");
        Ok(())
    }
}
