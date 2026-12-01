//! Crafting tables, furnaces and chests: placed where needed, reused while near, taken back
//! before the bot moves on.

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::find::work_cells;
use super::safety::safe_to_dig;
use crate::nav::Cell;
use crate::world::BlockPos;

/// A remembered station this close is walked to; farther ones are left behind.
const USABLE: i32 = 48;
/// The only stations the bot ever breaks again.
const TAKEN_ALONG: [&str; 2] = ["crafting_table", "furnace"];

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
        let rules = self.rules();
        let (x, y, z) = self.body.feet();
        // placing picks a spot up to three blocks away
        let around = [(-3, -3), (-3, 3), (3, -3), (3, 3), (0, 0)];
        if around.iter().any(|d| rules.protected(BlockPos::new(x + d.0, y, z + d.1))) {
            return soft(format!("too close to a protected area to place a {name}"));
        }
        let p = self.place_with_room(name)?;
        self.record_placed((p.x, p.y, p.z));
        self.state.stations.insert(name.to_string(), (p.x, p.y, p.z));
        self.state.save();
        Ok(p)
    }

    /// Place next to the bot, digging a niche first if there is no room (as in a tunnel).
    pub fn place_with_room(&mut self, name: &str) -> Res<BlockPos> {
        let first = self.body.place_nearby(name);
        let Err(Fail::Soft(why)) = first else { return first };
        let (x, y, z) = self.body.feet();
        let rules = self.rules();
        for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let niche = BlockPos::new(x + dx, y, z + dz);
            let ok = {
                let body = &self.body;
                safe_to_dig(&|q| body.block(q), &rules, niche)
            };
            let reach = self.body.can_reach(niche);
            if !(ok && reach) {
                let body = &self.body;
                let own = |q: BlockPos| rules.own.contains(&q);
                let why_not = super::structure::built_near(&|q| body.block(q), &own, niche);
                let crafted = super::protect::near_crafted(&|q| body.block(q), &rules, niche);
                self.say(format!("niche {niche:?}: {} safe {ok} reach {reach} built {why_not:?} crafted {crafted}", self.body.block(niche).unwrap_or("?")));
                continue;
            }
            let dug = self.body.dig(niche);
            let again = self.body.place_nearby(name);
            self.say(format!("niche {niche:?}: dug {:?}, place {:?}", dug.is_ok(), again.as_ref().map(|_| ()).map_err(|e| e.to_string())));
            if dug.is_ok() && !matches!(again, Err(Fail::Soft(_))) {
                return again;
            }
        }
        soft(why)
    }

    /// Take back the table and furnace next to the bot. Chests are never broken: their
    /// contents would spill. Failing is harmless: the station stays remembered.
    pub fn reclaim_stations(&mut self) -> Res<()> {
        let here = self.body.feet();
        let near: Vec<(String, Cell)> = self.state.stations.iter()
            .filter(|s| TAKEN_ALONG.contains(&s.0.as_str()) && !self.keep_stations.contains(s.0) && crate::survival::plan::stations::worth_reclaiming(s.0, distance(*s.1, here)))
            .map(|s| (s.0.clone(), *s.1))
            .collect();
        for (name, c) in near {
            let p = BlockPos::new(c.0, c.1, c.2);
            // a furnace drops nothing without a pickaxe
            let loses = name != "crafting_table" && !self.body.carried().tools.iter().any(|t| t.0.ends_with("_pickaxe"));
            // only the very block that was placed, never what stands there now
            if loses || self.body.block(p) != Some(name.as_str()) {
                continue;
            }
            let taken = self.go_to_block(p).and_then(|()| self.body.dig(p));
            match taken {
                Ok(()) => {
                    self.state.stations.remove(&name);
                    self.state.save();
                    // everything: a furnace may have held something
                    match self.body.collect(&[], 5.0) {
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
