//! The pure rules (`vein`, `junk`) applied to the loop: tier-checked ores, vein following,
//! torches in tunnels, and throwing junk away.

use super::body::{soft, Body, Res};
use super::ctx::Run;
use super::junk::{food_step, junk, Food};
use super::vein::{mining_order, ore_tier, torch_due, vein};
use crate::survival::plan::tools::tool_of;
use crate::world::BlockPos;
use std::collections::BTreeSet;

/// Blocks above the head that must all be open for the bot to count as under the sky.
const SKY: i32 = 10;

impl<B: Body> Run<B> {
    /// The best pickaxe level carried (`None`: bare hands).
    pub(super) fn pick_level(&self) -> Option<u8> {
        let tools = self.body.carried().tools;
        tools.iter().filter_map(|t| tool_of(&t.0)).filter(|k| k.0.name() == "pickaxe").map(|k| k.1).max()
    }

    /// The ores of `blocks` the pickaxe can harvest, most worth first; blocks that are not ores
    /// stay as they are. A set of ores of which none can be harvested is an error.
    pub(super) fn harvestable<'a>(&self, blocks: &[&'a str]) -> Res<Vec<&'a str>> {
        if blocks.iter().any(|b| ore_tier(b).is_none()) {
            return Ok(blocks.to_vec());
        }
        let ordered = self.pick_level().map(|level| mining_order(blocks, level)).unwrap_or_default();
        if ordered.is_empty() {
            return soft("the pickaxe is too weak for this ore");
        }
        Ok(ordered)
    }

    /// Remember the rest of the vein that `target` belonged to (call before it is dug).
    pub(super) fn follow_vein(&mut self, target: BlockPos) {
        let rules = self.rules();
        let found = {
            let body = &self.body;
            let view = |p| body.block(p);
            let ok = |p: BlockPos| super::safety::safe_to_dig(&view, &rules, p);
            vein(&view, target, &ok)
        };
        self.vein = found.into_iter().filter(|p| *p != target).collect();
    }

    /// Of the targets, only those of the vein being followed, if any are left.
    pub(super) fn prefer_vein(&mut self, found: Vec<BlockPos>) -> Vec<BlockPos> {
        let body = &self.body;
        self.vein.retain(|p| body.block(*p).is_some_and(|b| ore_tier(b).is_some()));
        let own: Vec<BlockPos> = found.iter().copied().filter(|p| self.vein.contains(p)).collect();
        if own.is_empty() { found } else { own }
    }

    /// Whether the bot is below solid ground.
    pub(super) fn underground(&self) -> bool {
        let (x, y, z) = self.body.feet();
        (2..=SKY).any(|d| self.body.block(BlockPos::new(x, y + d, z)).is_some_and(|b| !super::ground::passable(b) && !b.ends_with("_leaves") && !b.ends_with("_log")))
    }

    /// After a block was dug underground: a torch every few blocks, if one is carried.
    pub(super) fn lit_tunnel(&mut self) {
        if !self.underground() {
            self.dark = 0;
            return;
        }
        self.dark += 1;
        if !torch_due(self.dark, self.body.count("torch")) {
            return;
        }
        let before = self.body.count("torch");
        // one try per stretch: a torch that cannot be placed must not stall every step
        self.dark = 0;
        if let Ok(p) = self.body.place_nearby("torch") {
            // on record as its own, so it does not shield the rock around it from digging
            self.state.placed.insert((p.x, p.y, p.z));
        } else if self.body.count("torch") < before {
            // placed, but the answer was lost: whatever torches are near are the bot's
            let (x, y, z) = self.body.feet();
            for (dx, dy, dz) in (-3..=3).flat_map(|a| (-1..=2).flat_map(move |b| (-3..=3).map(move |c| (a, b, c)))) {
                let p = BlockPos::new(x + dx, y + dy, z + dz);
                if self.body.block(p).is_some_and(|n| n.ends_with("torch")) {
                    self.state.placed.insert((p.x, p.y, p.z));
                }
            }
        }
    }

    /// Throw junk away to make room; returns whether anything went.
    pub fn toss_junk(&mut self, needed: &BTreeSet<String>) -> Res<bool> {
        let mut any = false;
        for (item, n) in junk(&self.body.carried(), needed) {
            any |= self.body.toss(&item, n).is_ok_and(|n| n > 0);
        }
        Ok(any)
    }

    /// What the food loop adds to the wishes: cooked meat for raw, so the planner smelts it.
    pub(super) fn food_wants(&self) -> Option<(String, u32)> {
        let inv = self.body.carried();
        match food_step(&inv, self.body.food(), false, false) {
            Food::Cook(raw) => Some((format!("cooked_{raw}"), inv.items.get(raw).copied().unwrap_or(0))),
            _ => None,
        }
    }
}
