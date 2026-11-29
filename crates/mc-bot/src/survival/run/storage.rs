//! A full inventory: spare things go into a chest the bot places and remembers.

use super::body::{soft, Body, Res};
use super::ctx::{Run, SCAFFOLD};
use super::explore::Explorer;
use super::task::next_task;
use crate::nav::Cell;
use crate::survival::act::tables::nutrition;
use crate::survival::plan::Inventory;
use crate::world::BlockPos;
use std::collections::{BTreeMap, BTreeSet};

/// Building blocks worth carrying along.
const KEEP_SCAFFOLD: u32 = 64;

/// What to put away: everything but tools, food, some scaffold and what is about to be used.
pub fn spare(inv: &Inventory, needed: &BTreeSet<String>) -> Vec<(String, u32)> {
    let mut kept = 0;
    let mut out = Vec::new();
    for name in SCAFFOLD.iter().rev() {
        let have = inv.items.get(*name).copied().unwrap_or(0);
        let keep = have.min(KEEP_SCAFFOLD - kept);
        kept += keep;
        if have > keep && !needed.contains(*name) {
            out.push((name.to_string(), have - keep));
        }
    }
    let station = |n: &str| matches!(n, "crafting_table" | "furnace" | "chest");
    out.extend(inv.items.iter()
        .filter(|(n, _)| !SCAFFOLD.contains(&n.as_str()) && !needed.contains(*n))
        .filter(|(n, _)| !station(n) && nutrition(n).is_none())
        .map(|(n, c)| (n.clone(), *c)));
    out
}

impl<B: Body> Run<B> {
    pub fn make_room(&mut self, needed: &BTreeSet<String>) -> Res<()> {
        // junk needs no chest: throw it away first
        if self.toss_junk(needed)? {
            return Ok(());
        }
        let items = spare(&self.body.carried(), needed);
        if items.is_empty() {
            // nothing to spare: use the slots that are left
            self.squeeze = self.body.free_slots() > 0;
            return soft("the inventory is full of things that are all needed");
        }
        let chest = match self.station("chest") {
            Ok(p) => p,
            Err(_) => {
                self.build_chest()?;
                self.station("chest")?
            }
        };
        match self.put_into(chest, &items)? {
            0 => soft("the chest is full"),
            _ => Ok(()),
        }
    }

    /// Move `items` into the bot's chest at `chest` and remember them. Returns how many kinds
    /// went in; none means the chest is full.
    pub fn put_into(&mut self, chest: BlockPos, items: &[(String, u32)]) -> Res<usize> {
        let moved = self.body.deposit(chest, items)?;
        let key = (chest.x, chest.y, chest.z);
        if !self.state.chests.iter().any(|c| c.0 == key) {
            self.state.chests.push((key, BTreeMap::new()));
        }
        for c in self.state.chests.iter_mut().filter(|c| c.0 == key) {
            for (item, n) in &moved {
                *c.1.entry(item.clone()).or_default() += n;
            }
        }
        self.say(format!("stored {} kinds of items", moved.len()));
        if moved.is_empty() {
            // this one takes nothing more: the next call places another
            self.state.stations.remove("chest");
        }
        self.state.save();
        Ok(moved.len())
    }

    /// Make a chest, gathering its wood if need be.
    pub fn build_chest(&mut self) -> Res<()> {
        let wanted = BTreeMap::from([("chest".to_string(), 1)]);
        let before = self.squeeze;
        self.squeeze = true;
        let mut explorer = Explorer::default();
        let mut built = Ok(());
        for _ in 0..12 {
            let steps = self.current_plan(&wanted);
            let Some(task) = next_task(&steps) else { break };
            built = self.execute(task, &mut explorer);
            if built.is_err() {
                break;
            }
        }
        self.squeeze = before;
        built
    }

    /// Take up to `count` of `item` out of the chests.
    pub fn fetch(&mut self, item: &str, count: u32) -> Res<()> {
        self.fetch_where(item, count, &|_| true)
    }

    /// [`Run::fetch`] from the chests `from` accepts.
    pub fn fetch_where(&mut self, item: &str, mut count: u32, from: &dyn Fn(Cell) -> bool) -> Res<()> {
        for i in 0..self.state.chests.len() {
            let (c, held) = (self.state.chests[i].0, self.state.chests[i].1.get(item).copied().unwrap_or(0));
            let take = if from(c) { held.min(count) } else { 0 };
            if take == 0 {
                continue;
            }
            let p = BlockPos::new(c.0, c.1, c.2);
            self.go_to_block_far(p)?;
            let got = self.body.withdraw(p, item, take)?;
            // a chest that gave less than recorded does not hold it any more
            let rest = if got < take { 0 } else { held.saturating_sub(got) };
            self.state.chests[i].1.insert(item.to_string(), rest);
            self.state.save();
            count -= got.min(count);
            if count == 0 {
                break;
            }
        }
        Ok(())
    }

    fn go_to_block_far(&mut self, p: BlockPos) -> Res<()> {
        self.travel_to(p.x, p.z, 12)?;
        self.go_to_block(p)
    }
}
