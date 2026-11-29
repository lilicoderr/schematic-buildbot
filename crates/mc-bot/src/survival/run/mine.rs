//! Breaking one source block: pick the cheapest to get at, go there, dig, pick up.

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::find::{targets_with, work_cells};
use super::gather::{Quarry, DROPS};
use super::path::Limits;

/// A search for the way to one block is short: the targets are the nearest ones.
const MINE: Limits = Limits { nodes: 6_000, radius: 32 };
use std::collections::HashSet;

impl<B: Body> Run<B> {
    /// Break one source block and pick up what it drops; `false` when none is in sight.
    pub(super) fn mine_one(&mut self, quarry: &Quarry, banned: &mut HashSet<crate::world::BlockPos>) -> Res<bool> {
        let blocks = self.harvestable(&quarry.blocks)?;
        let gear = self.gear();
        gear.checked.replace(std::mem::take(&mut self.dig_ok));
        let found = {
            let body = &self.body;
            let view = |p| body.block(p);
            targets_with(&view, &|p| gear.diggable(&view, p), body.feet(), &blocks, banned)
        };
        let found = self.prefer_vein(found);
        let cells = work_cells(&|p| self.body.block(p), &found);
        if found.is_empty() {
            self.dig_ok = gear.checked.take();
            return Ok(false);
        }
        let goal = |c| cells.contains_key(&c);
        let near = |c: (i32, i32, i32)| {
            let d = found.iter().map(|t| (t.x - c.0).abs() + (t.y - c.1).abs() + (t.z - c.2).abs()).min();
            d.map_or(0, |d| (d - 4).max(0) as u32 * 8)
        };
        let planned = self.plan_way_with(&gear, &goal, &near, MINE);
        self.dig_ok = gear.checked.take();
        let Some(way) = planned else {
            if std::env::var_os("SURVIVAL_DIAG").is_some() {
                let near: Vec<_> = found.iter().take(4).map(|t| (t.x, t.y, t.z)).collect();
                self.say(format!("DIAG {} targets {near:?}, {} work cells, feet {:?}", found.len(), cells.len(), self.body.feet()));
                let diag = self.surroundings();
                self.say(diag);
            }
            // only the nearest are given up: the others may be reachable from elsewhere
            banned.extend(found.into_iter().take(6));
            return soft("no safe way to any of those in sight");
        };
        let end = way.last().map_or_else(|| self.body.feet(), |m| m.to);
        let target = cells[&end];
        // walk the way just planned; only when it breaks is a new one made
        let mut walked = true;
        for step in &way {
            if self.upkeep()? {
                walked = false;
                break;
            }
            match self.do_move(step) {
                Ok(()) => {}
                Err(Fail::Soft(_)) => {
                    walked = false;
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        if !walked || self.body.feet() != end {
            if let Err(e) = self.go(&|_, c| c == end, &near) {
                banned.insert(target);
                return Err(e);
            }
        }
        // the way itself may have taken the target
        if !self.body.block(target).is_some_and(|n| quarry.blocks.contains(&n)) {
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
