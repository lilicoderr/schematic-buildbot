//! Keeping the inventory stocked from the supply chests.

use super::excursion::window;
use super::needs::{carry_list, step_items};
use super::supply::{carried, go_to, reachable, withdraw};
use crate::plan::{Plan, Step};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::tables::max_stack;
use crate::survival::act::Hands;
use crate::world::BlockPos;

/// Steps looked ahead when deciding to restock while a chest is easy to reach.
const LOOKAHEAD: usize = 24;
const SLOTS: u32 = 36;

pub struct Supply<'a> {
    pub plan: &'a Plan,
    pub chests: &'a [BlockPos],
    pub scaffold: &'a str,
    pub reserve: u32,
    /// Trips to the chests so far.
    pub trips: u32,
    /// No early trip before this step: the last one brought nothing.
    pub quiet_until: usize,
    /// The steps before which a chest can be reached ([`safe_steps`]).
    pub safe: Vec<bool>,
}

/// What the steps from `from` (at most `count` of them) will take from the inventory.
fn upcoming(plan: &Plan, from: usize, count: usize, scaffold: &str) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for st in plan.steps.iter().skip(from).take(count) {
        let mut items = step_items(st);
        if matches!(st, Step::Support { .. } | Step::Pillar(_)) {
            items.push((scaffold.to_string(), 1));
        }
        for (item, n) in items {
            match out.iter_mut().find(|o| o.0 == item) {
                Some(o) => o.1 += n,
                None => out.push((item, n)),
            }
        }
    }
    out
}

impl Supply<'_> {
    fn short(&self, h: &Hands, from: usize, count: usize) -> Option<String> {
        upcoming(self.plan, from, count, self.scaffold).into_iter().find(|(i, n)| h.count_of(i) < *n as i32).map(|u| u.0)
    }

    /// Go to the chests, fill up for what comes next, and come back to the same cell.
    pub fn trip(&mut self, h: &mut Hands, from: usize) -> Result<u32> {
        if h.inv.open.is_some() {
            h.close_container()?;
        }
        let home = h.cell();
        // tools and anything else not being restocked keep their slots; two stay free for drops
        let wanted = carry_list(self.plan, from, self.scaffold, self.reserve.min(64), SLOTS);
        let others = carried(h)
            .into_iter()
            .filter(|(i, _)| !wanted.iter().any(|w| &w.0 == i))
            .map(|(i, n)| n.div_ceil(u32::from(max_stack(&i))))
            .sum::<u32>();
        let list = carry_list(self.plan, from, self.scaffold, self.reserve.min(64), SLOTS.saturating_sub(others + 2));
        let taken = withdraw(h, self.chests, &list)?;
        self.trips += 1;
        go_to(h, home)?;
        Ok(taken)
    }

    /// Before step `i`: it must have its items. Wherever a chest can be reached, restock unless
    /// the pockets last until the next such place; and in any case when the step would run out.
    pub fn ensure(&mut self, h: &mut Hands, i: usize) -> Result<()> {
        let now = self.short(h, i, 1);
        let early = i >= self.quiet_until
            && self.safe.get(i) == Some(&true)
            && self.short(h, i, window(&self.safe, i, LOOKAHEAD)).is_some();
        if now.is_none() && !early {
            return Ok(());
        }
        let can_go = self.chests.iter().any(|&c| reachable(h, c).is_some());
        if can_go {
            // an early trip that brings nothing is not repeated until the step really runs out
            if self.trip(h, i)? == 0 {
                self.quiet_until = i + LOOKAHEAD;
            }
        }
        match self.short(h, i, 1) {
            None => Ok(()),
            Some(item) if can_go => fail(format!("out of {item}: neither the inventory nor the chests have it")),
            Some(item) => fail(format!("out of {item}, and there is no ground route to a chest and back from here")),
        }
    }
}
