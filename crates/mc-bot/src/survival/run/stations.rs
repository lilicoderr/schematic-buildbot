//! Crafting tables, furnaces and chests: placed where needed, reused while near, taken back
//! before the bot moves on.

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::find::work_cells;
use super::ground::passable;
use super::safety::safe_to_dig;
use crate::nav::Cell;
use crate::world::BlockPos;

/// A remembered station this close is walked to; farther ones are left behind.
const USABLE: i32 = 48;
/// Stations this close are picked up before gathering.
const RECLAIM: i32 = 8;

fn distance(a: Cell, b: Cell) -> i32 {
    (a.0 - b.0).abs() + (a.2 - b.2).abs() + 2 * (a.1 - b.1).abs()
}

impl<B: Body> Run<B> {
    /// Stations the planner may count on.
    pub fn stations_near(&self) -> Vec<String> {
        let here = self.body.feet();
        let near = self.state.stations.iter().filter(|s| distance(*s.1, here) <= USABLE);
        near.map(|s| s.0.clone()).collect()
    }

    /// Walk to where the block at `p` can be clicked.
    pub fn go_to_block(&mut self, p: BlockPos) -> Res<()> {
        if self.body.can_reach(p) {
            return Ok(());
        }
        let cells = {
            let body = &self.body;
            work_cells(&|q| body.block(q), &[p])
        };
        let estimate = move |c: Cell| (distance(c, (p.x, p.y, p.z)) - 4).max(0) as u32 * 8;
        self.go(&|b, c| cells.contains_key(&c) || (c == b.feet() && b.can_reach(p)), &estimate)
    }

    /// A placed station of this kind, within reach.
    pub fn station(&mut self, name: &str) -> Res<BlockPos> {
        if let Some(&c) = self.state.stations.get(name) {
            let p = BlockPos::new(c.0, c.1, c.2);
            if distance(c, self.body.feet()) <= USABLE {
                match self.go_to_block(p) {
                    Ok(()) if self.body.block(p) == Some(name) => return Ok(p),
                    Ok(()) | Err(Fail::Soft(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            self.state.stations.remove(name);
            self.state.save();
        }
        if self.body.count(name) == 0 {
            return soft(format!("no {name} here"));
        }
        let p = self.place_with_room(name)?;
        self.state.stations.insert(name.to_string(), (p.x, p.y, p.z));
        self.state.save();
        Ok(p)
    }

    /// Place next to the bot, digging a niche first if there is no room (as in a tunnel).
    pub fn place_with_room(&mut self, name: &str) -> Res<BlockPos> {
        let first = self.body.place_nearby(name);
        let Err(Fail::Soft(why)) = first else { return first };
        let (x, y, z) = self.body.feet();
        for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let niche = BlockPos::new(x + dx, y, z + dz);
            let ok = {
                let body = &self.body;
                safe_to_dig(&|q| body.block(q), niche)
            };
            if ok && self.body.can_reach(niche) && self.body.dig(niche).is_ok() {
                let again = self.body.place_nearby(name);
                if !matches!(again, Err(Fail::Soft(_))) {
                    return again;
                }
            }
        }
        soft(why)
    }

    /// Take back the stations next to the bot. Failing is harmless: they stay remembered.
    pub fn reclaim_stations(&mut self) -> Res<()> {
        let here = self.body.feet();
        let near: Vec<(String, Cell)> = self.state.stations.iter()
            .filter(|s| distance(*s.1, here) <= RECLAIM)
            .map(|s| (s.0.clone(), *s.1))
            .collect();
        for (name, c) in near {
            let p = BlockPos::new(c.0, c.1, c.2);
            // a furnace drops nothing without a pickaxe
            let loses = name != "crafting_table" && !self.body.carried().tools.iter().any(|t| t.0.ends_with("_pickaxe"));
            if loses || self.body.block(p).is_none_or(passable) {
                continue;
            }
            let taken = self.go_to_block(p).and_then(|()| self.body.dig(p));
            match taken {
                Ok(()) => {
                    self.state.stations.remove(&name);
                    self.state.save();
                    match self.body.collect(&[&name], 7.0) {
                        Ok(()) | Err(Fail::Soft(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
                Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}
