//! A rough clock for a plan: how long the bot needs for it, in seconds. Used to compare plans
//! (fuel choice, batching) and to tell the player what to expect; walking is a flat allowance.

use super::graph::{Action, SurvivalPlan};

/// Seconds a furnace needs per item (200 ticks).
pub const SMELT_SECS: f64 = 10.0;
/// Walking, aiming and picking up per block broken.
const PER_BREAK: f64 = 0.6;
/// Opening a window, moving the stacks and closing it.
const WINDOW: f64 = 1.5;
/// One more craft inside an open window (a shift-click takes them all, so this is small).
const PER_CRAFT: f64 = 0.15;
/// A person doing it: no estimate means no bound, so a fixed pessimistic value.
const MANUAL: f64 = 120.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Estimate {
    pub gather: f64,
    pub craft: f64,
    /// Furnace time. It runs while the bot works elsewhere, so `total` only counts the part
    /// that nothing else can hide (the whole of it when it is the last thing to do).
    pub smelt: f64,
    pub total: f64,
}

pub fn seconds(action: &Action) -> f64 {
    match action {
        Action::Gather { breaks, dig_ticks, .. } => *dig_ticks as f64 / 20.0 + f64::from(*breaks) * PER_BREAK,
        Action::Craft { times, table, .. } => WINDOW * f64::from(u8::from(*table)) + 0.5 + PER_CRAFT * f64::from(*times),
        Action::Hunt { seconds, .. } => f64::from(*seconds),
        Action::Smelt { count, .. } => WINDOW * 2.0 + SMELT_SECS * f64::from(*count),
        Action::Smith { count, .. } => WINDOW + f64::from(*count),
        Action::Manual { .. } => MANUAL,
    }
}

/// Serial time with the furnace overlapped: while an item cooks, the bot may go on with tasks
/// that do not need it. Tasks are in dependency order, so a task waits only for its own deps.
pub fn estimate(plan: &SurvivalPlan) -> Estimate {
    let mut e = Estimate::default();
    let mut done = vec![0.0f64; plan.tasks.len()];
    let mut bot = 0.0f64;
    let mut furnace = 0.0f64;
    for t in &plan.tasks {
        let ready = t.deps.iter().map(|&d| done[d]).fold(0.0, f64::max);
        let secs = seconds(&t.action);
        match &t.action {
            Action::Smelt { count, .. } => {
                // the bot only loads and collects; the furnace does the cooking
                let load = WINDOW * 2.0;
                let start = ready.max(furnace).max(bot) + load / 2.0;
                bot = start;
                furnace = start + SMELT_SECS * f64::from(*count);
                done[t.id] = furnace + load / 2.0;
                e.smelt += secs;
            }
            a => {
                let start = ready.max(bot);
                bot = start + secs;
                done[t.id] = bot;
                match a {
                    Action::Gather { .. } | Action::Hunt { .. } => e.gather += secs,
                    _ => e.craft += secs,
                }
            }
        }
        e.total = e.total.max(done[t.id]);
    }
    e
}

#[cfg(test)]
mod tests {
    use super::super::{plan, Inventory};
    use super::*;
    use std::collections::BTreeMap;

    fn want(item: &str, n: u32) -> BTreeMap<String, u32> {
        BTreeMap::from([(item.to_string(), n)])
    }

    #[test]
    fn smelting_costs_ten_seconds_per_item() {
        let have = Inventory::parse("furnace 1\ncoal 8\nraw_iron 9").unwrap();
        let one = estimate(&plan(&want("iron_ingot", 1), &have));
        let nine = estimate(&plan(&want("iron_ingot", 9), &have));
        assert!((nine.total - one.total - 8.0 * SMELT_SECS).abs() < 1e-6, "{one:?} {nine:?}");
        assert!(one.total >= SMELT_SECS);
    }
}
