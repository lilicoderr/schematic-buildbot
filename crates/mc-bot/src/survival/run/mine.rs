//! Breaking one source block: pick the cheapest to get at, go there, dig, pick up.

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::find::{targets_with, work_cells, XRAY_FAKE_LIMIT};
use super::gather::{Quarry, DROPS};
use super::ground::is_ore;
use super::path::Limits;

/// A search for the way to one block is short: the targets are the nearest ones.
const MINE: Limits = Limits { nodes: 6_000, radius: 32, time: std::time::Duration::from_secs(5) };
use std::collections::HashSet;

impl<B: Body> Run<B> {
    /// Break one source block and pick up what it drops; `false` when none is in sight.
    pub(super) fn mine_one(&mut self, quarry: &Quarry, banned: &mut HashSet<crate::world::BlockPos>) -> Res<bool> {
        let blocks = self.harvestable(&quarry.blocks)?;
        let mut gear = self.gear();
        // only a search for beds (the bed step) may dig a lone bed; everything else keeps the rules
        gear.beds = quarry.blocks.iter().any(|b| b.ends_with("_bed"));
        gear.checked.replace(std::mem::take(&mut self.dig_ok));
        gear.signs.replace(std::mem::take(&mut self.sign_ok));
        let xray = self.xray;
        let found = {
            let body = &self.body;
            let view = |p| body.block(p);
            targets_with(&view, &|p| gear.diggable(&view, p), body.feet(), &blocks, banned, xray)
        };
        #[cfg(test)]
        self.say(format!("LOOK targets done {}", super::mock::LOOKS.with(std::cell::Cell::get)));
        let found = self.prefer_vein(found);
        // with x-ray, the ores picked now are checked again when the bot gets to them
        let ore_picks: HashSet<crate::world::BlockPos> = if xray {
            found.iter().copied().filter(|t| self.body.block(*t).is_some_and(is_ore)).collect()
        } else {
            HashSet::new()
        };
        if found.is_empty() {
            self.dig_ok = gear.checked.take();
            self.sign_ok = gear.signs.take();
            return Ok(false);
        }
        // a target within reach of the spot the bot stands on is simply broken: no search
        let here = self.body.feet();
        let direct = found.iter().copied().find(|t| !(t.x == here.0 && t.z == here.2 && t.y < here.1) && self.body.can_reach(*t));
        let target = if let Some(t) = direct {
            self.dig_ok = gear.checked.take();
            self.sign_ok = gear.signs.take();
            t
        } else {
            let cells = work_cells(&|p| self.body.block(p), &found);
            let goal = |c| cells.contains_key(&c);
            let near = |c: (i32, i32, i32)| {
                let d = found.iter().map(|t| (t.x - c.0).abs() + (t.y - c.1).abs() + (t.z - c.2).abs()).min();
                d.map_or(0, |d| (d - 4).max(0) as u32 * 40)
            };
            #[cfg(test)]
            self.say(format!("LOOK cells done {}", super::mock::LOOKS.with(std::cell::Cell::get)));
            let planned = self.plan_way_with(&gear, &goal, &near, MINE);
            self.dig_ok = gear.checked.take();
            self.sign_ok = gear.signs.take();
            let Some(way) = planned else {
                if std::env::var_os("SURVIVAL_DIAG").is_some() {
                    let near: Vec<_> = found.iter().take(4).map(|t| (t.x, t.y, t.z)).collect();
                    self.say(format!("DIAG {} targets {near:?}, {} work cells, feet {:?}", found.len(), cells.len(), self.body.feet()));
                    let diag = self.surroundings();
                    self.say(diag);
                }
                // the goal held a work cell of every one of them: none is in reach from here, so the
                // next round must not search again for the very same blocks (each failure is a full search)
                banned.extend(found);
                return soft("no safe way to any of those in sight");
            };
            let end = way.last().map_or_else(|| self.body.feet(), |m| m.to);
            let target = cells[&end];
            // walk the way just planned; when it breaks, this target is left and another is chosen
            for step in &way {
                if self.upkeep()? {
                    banned.insert(target);
                    return soft("the world changed on the way");
                }
                match self.do_move(step) {
                    Ok(()) => {}
                    Err(Fail::Soft(why)) => {
                        banned.insert(target);
                        return soft(why);
                    }
                    Err(e) => return Err(e),
                }
            }
            if self.body.feet() != end {
                banned.insert(target);
                return soft("ended elsewhere than planned");
            }
            target
        };
        // the way itself may have taken the target
        let now = self.body.block(target);
        if !now.is_some_and(|n| quarry.blocks.contains(&n)) {
            if ore_picks.contains(&target) {
                // an ore in sight that is not one now: an anti-xray fake
                self.fake_ores += 1;
                banned.insert(target);
                self.say(format!("xray: {target:?} was no ore ({now:?}): fake {} of {XRAY_FAKE_LIMIT}", self.fake_ores));
                if self.fake_ores >= XRAY_FAKE_LIMIT {
                    self.xray = false;
                    self.say("xray: off for this run after fake ores");
                }
            }
            return Ok(true);
        }
        self.follow_vein(target);
        let dug = if self.body.can_reach(target) { self.body.dig(target) } else { soft("it cannot be seen from here") };
        if dug.is_err() {
            banned.insert(target);
        }
        dug?;
        self.forget_placed(target);
        self.lit_tunnel();
        match self.body.collect(&quarry.items, DROPS) {
            Ok(()) | Err(Fail::Soft(_)) => Ok(true),
            Err(e) => Err(e),
        }
    }
}
