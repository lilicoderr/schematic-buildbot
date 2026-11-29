//! After smelts are merged into batches their fuel is rounded up once, but the fuel was gathered
//! per unmerged smelt. This trims the gathering to what the merged plan burns and uses.

use super::data::Data;
use super::graph::{Action, Task};
use std::collections::BTreeMap;

/// Total units of each item that tasks consume.
fn demand(tasks: &[Task]) -> BTreeMap<String, u64> {
    let mut d: BTreeMap<String, u64> = BTreeMap::new();
    for t in tasks {
        match &t.action {
            Action::Smelt { input, count, fuel, fuel_count, .. } => {
                *d.entry(input.clone()).or_default() += u64::from(*count);
                *d.entry(fuel.clone()).or_default() += u64::from(*fuel_count);
            }
            Action::Craft { inputs, times, .. } => {
                for (i, n) in inputs {
                    *d.entry(i.clone()).or_default() += u64::from(n * times);
                }
            }
            Action::Smith { inputs, count, .. } => {
                for (i, n) in inputs {
                    *d.entry(i.clone()).or_default() += u64::from(n * count);
                }
            }
            Action::Manual { inputs, .. } => {
                for (i, n) in inputs {
                    *d.entry(i.clone()).or_default() += u64::from(*n);
                }
            }
            Action::Gather { .. } | Action::Hunt { .. } => {}
        }
    }
    d
}

/// Lowers fuel gathering to the merged demand. Returns the units saved per item.
pub fn trim(tasks: &mut [Task], from_inventory: &BTreeMap<String, u32>, wanted: &BTreeMap<String, u32>) -> BTreeMap<String, u32> {
    let mut need = demand(tasks);
    for (item, n) in wanted {
        *need.entry(item.clone()).or_default() += u64::from(*n);
    }
    let mut saved = BTreeMap::new();
    for fuel in Data::get().fuels.keys().copied() {
        let made_otherwise = tasks.iter().any(|t| !matches!(t.action, Action::Gather { .. }) && t.action.output().0 == fuel);
        let gathers: Vec<usize> = (0..tasks.len()).filter(|&i| matches!(&tasks[i].action, Action::Gather { item, .. } if item == fuel)).collect();
        if made_otherwise || gathers.is_empty() {
            continue;
        }
        let held = u64::from(from_inventory.get(fuel).copied().unwrap_or(0));
        let mut excess = {
            let got: u64 = gathers.iter().map(|&i| u64::from(tasks[i].action.output().1)).sum();
            got.saturating_sub(need.get(fuel).copied().unwrap_or(0).saturating_sub(held))
        };
        let total = excess;
        for &i in gathers.iter().rev() {
            let Action::Gather { count, breaks, dig_ticks, .. } = &mut tasks[i].action else { continue };
            // keep at least one unit per task so the task stays valid
            let cut = excess.min(u64::from(*count) - 1);
            if cut == 0 {
                continue;
            }
            let (old, new) = (u64::from(*count), u64::from(*count) - cut);
            *breaks = (u64::from(*breaks) * new).div_ceil(old).max(1) as u32;
            *dig_ticks = *dig_ticks * new / old;
            *count = new as u32;
            excess -= cut;
        }
        if total > excess {
            saved.insert(fuel.to_string(), (total - excess) as u32);
        }
    }
    saved
}
