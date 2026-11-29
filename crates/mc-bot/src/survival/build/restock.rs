//! Keeping the inventory stocked from the supply chests. The rules only see [`Stores`], so tests
//! run them on a simulated inventory; the live one is [`super::supply::Live`].

use super::excursion::window;
use super::needs::{carry_list, step_items, Stock};
use crate::plan::{Plan, Step};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::tables::{max_damage, max_stack, nutrition};

/// Steps looked ahead when deciding to restock while a chest is easy to reach.
const LOOKAHEAD: usize = 24;
const SLOTS: u32 = 36;
/// Slots left free for what is picked up on the way.
const KEEP_FREE: u32 = 2;

/// What one visit to the chests does.
#[derive(Debug, Default, PartialEq)]
pub struct Load {
    /// First put these back, in whole stacks, until at most this many are held.
    pub put_away: Vec<(String, u32)>,
    /// Then take until this many of each are held, in this order, as far as there is room.
    pub take: Vec<(String, u32)>,
}

pub trait Stores {
    /// Items of this kind in main inventory and hotbar.
    fn count(&self, item: &str) -> u32;
    fn held(&self) -> Stock;
    /// Whether some chest can be walked to from here, with a way back.
    fn can_restock(&mut self) -> bool;
    /// Go to the chests, do `load`, come back. Returns how many items were taken.
    fn exchange(&mut self, load: &Load) -> Result<u32>;
}

fn slots(item: &str, count: u32) -> u32 {
    count.div_ceil(u32::from(max_stack(item)))
}

/// What to put away and take for the plan from step `from` on. Whatever is held beyond what is
/// to be carried goes back, but only when everything still needed does not fit anyway.
pub fn load_for(plan: &Plan, from: usize, scaffold: &str, held: &Stock) -> Load {
    let all = carry_list(plan, from, scaffold, u32::MAX);
    let needed = |item: &str| all.iter().any(|l| l.0 == item);
    // tools and anything else the plan does not use keep their slots
    let others = |keep: &dyn Fn(&str) -> bool| -> u32 {
        held.iter().filter(|(i, _)| !needed(i) && keep(i)).map(|(i, &n)| slots(i, n)).sum()
    };
    let room = |used: u32| SLOTS.saturating_sub(used + KEEP_FREE);
    let take = carry_list(plan, from, scaffold, room(others(&|_| true)));
    if take == all {
        return Load { put_away: Vec::new(), take };
    }
    // pockets are tight: tools and food stay, other things the plan does not use go back
    let stays = |i: &str| max_damage(i).is_some() || nutrition(i).is_some();
    let take = carry_list(plan, from, scaffold, room(others(&stays)));
    let mut put_away = Vec::new();
    for (item, &n) in held {
        if !needed(item) {
            if !stays(item) {
                put_away.push((item.clone(), 0));
            }
            continue;
        }
        let listed = take.iter().find(|l| &l.0 == item).map_or(0, |l| l.1);
        if slots(item, n) > slots(item, listed) {
            put_away.push((item.clone(), listed));
        }
    }
    Load { put_away, take }
}

pub struct Supply<'a> {
    pub plan: &'a Plan,
    pub scaffold: &'a str,
    /// Trips to the chests so far.
    pub trips: u32,
    /// The last early trip brought nothing: no other one before this step, if a later chance
    /// comes before it.
    pub quiet_until: usize,
    /// The steps before which a chest can be reached ([`super::excursion::safe_steps`]).
    pub safe: Vec<bool>,
}

/// What the steps from `from` (at most `count` of them) will take from the inventory.
fn upcoming(plan: &Plan, from: usize, count: usize, scaffold: &str) -> Stock {
    let mut out = Stock::new();
    for st in plan.steps.iter().skip(from).take(count) {
        let mut items = step_items(st);
        if matches!(st, Step::Support { .. } | Step::Pillar(_)) {
            items.push((scaffold.to_string(), 1));
        }
        for (item, n) in items {
            *out.entry(item).or_default() += n;
        }
    }
    out
}

impl Supply<'_> {
    fn short(&self, s: &dyn Stores, from: usize, count: usize) -> Option<String> {
        upcoming(self.plan, from, count, self.scaffold).into_iter().find(|(i, n)| s.count(i) < *n).map(|u| u.0)
    }

    /// Go to the chests and fill up for what comes next.
    pub fn trip(&mut self, s: &mut dyn Stores, from: usize) -> Result<u32> {
        let load = load_for(self.plan, from, self.scaffold, &s.held());
        let taken = s.exchange(&load)?;
        self.trips += 1;
        Ok(taken)
    }

    /// Waiting is only safe while another place to restock comes before the wait ends.
    fn waits(&self, i: usize) -> bool {
        let end = self.quiet_until.min(self.safe.len());
        i + 1 < end && self.safe[i + 1..end].iter().any(|s| *s)
    }

    /// Before step `i`: it must have its items. Wherever a chest can be reached, restock unless
    /// the pockets last until the next such place; and in any case when the step would run out.
    pub fn ensure(&mut self, s: &mut dyn Stores, i: usize) -> Result<()> {
        let now = self.short(s, i, 1);
        let early = self.safe.get(i) == Some(&true)
            && !self.waits(i)
            && self.short(s, i, window(&self.safe, i, LOOKAHEAD)).is_some();
        if now.is_none() && !early {
            return Ok(());
        }
        let can_go = s.can_restock();
        if can_go && self.trip(s, i)? == 0 {
            self.quiet_until = i + LOOKAHEAD;
        }
        match self.short(s, i, 1) {
            None => Ok(()),
            Some(item) if can_go => fail(format!("out of {item}: neither the inventory nor the chests have it, or there is no room")),
            Some(item) => fail(format!("out of {item}, and there is no ground route to a chest and back from here")),
        }
    }
}

#[cfg(test)]
#[path = "restock_tests.rs"]
mod tests;
