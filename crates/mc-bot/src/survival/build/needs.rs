//! What a slice plan costs in survival: block items, scaffold and tools. Pure.

use crate::materials::items_for;
use crate::plan::{Plan, Step};
use crate::schematic::Block;
use crate::survival::act::tables::max_stack;
use std::collections::BTreeMap;

pub type Stock = BTreeMap<String, u32>;

/// Cheap full blocks usable as scaffold, preferred first. Dirt drops by hand.
pub const SCAFFOLD_ITEMS: [&str; 2] = ["dirt", "cobblestone"];
/// Spare scaffold for drops that cannot be fetched back at once: at least this many.
const SPARE: u32 = 8;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Needs {
    /// Items the blueprint's blocks consume.
    pub blocks: Stock,
    /// Scaffold blocks placed over the whole plan.
    pub scaffold_total: u32,
    /// Most scaffold standing at the same time.
    pub scaffold_peak: u32,
    /// States no inventory item can produce (the build is refused).
    pub unsupported: Vec<String>,
}

impl Needs {
    /// Scaffold items the bot insists on carrying or having in a chest.
    pub fn scaffold_required(&self) -> u32 {
        if self.scaffold_total == 0 {
            0
        } else {
            self.scaffold_peak + SPARE.max(self.scaffold_peak / 10)
        }
    }
}

/// The items one `PLACE` step consumes.
pub fn step_items(st: &Step) -> Vec<(String, u32)> {
    match st {
        Step::Place { pos, state, .. } => {
            let block = Block::from_state(*pos, state);
            items_for(&block).into_iter().map(|(i, n)| (i, n as u32)).collect()
        }
        _ => Vec::new(),
    }
}

pub fn needs(plan: &Plan, known_item: &dyn Fn(&str) -> bool) -> Needs {
    needs_from(plan, 0, known_item)
}

/// What the steps from `from` on still cost, counting the scaffold already standing then.
pub fn needs_from(plan: &Plan, from: usize, known_item: &dyn Fn(&str) -> bool) -> Needs {
    let mut out = Needs::default();
    let (mut standing, mut at_start) = (0u32, 0u32);
    for (i, st) in plan.steps.iter().enumerate() {
        if i == from {
            at_start = standing;
        }
        match st {
            Step::Place { state, .. } if i >= from => {
                let items = step_items(st);
                // potted plants take two uses on one block, which the plan does not express
                let bad = items.len() != 1 || items.iter().any(|(i, _)| !known_item(i)) || state.starts_with("potted_");
                if bad {
                    if !out.unsupported.contains(state) {
                        out.unsupported.push(state.clone());
                    }
                    continue;
                }
                for (item, n) in items {
                    *out.blocks.entry(item).or_default() += n;
                }
            }
            Step::Support { .. } | Step::Pillar(_) => {
                standing += 1;
                if i >= from {
                    out.scaffold_total += 1;
                    out.scaffold_peak = out.scaffold_peak.max(standing.saturating_sub(at_start));
                }
            }
            Step::Break(_) => standing = standing.saturating_sub(1),
            _ => {}
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shortfall {
    pub item: String,
    pub need: u32,
    pub have: u32,
}

/// Pick the scaffold block and check the stock covers everything. On failure the full list of
/// what is short, scaffold included.
pub fn check(needs: &Needs, stock: &Stock, forced: Option<&str>) -> Result<String, Vec<Shortfall>> {
    let have = |i: &str| stock.get(i).copied().unwrap_or(0);
    let wanted = |i: &str| needs.blocks.get(i).copied().unwrap_or(0);
    let pickaxe = stock.iter().any(|(i, n)| *n > 0 && i.ends_with("_pickaxe"));
    let spare = needs.scaffold_required();
    let fits = |s: &str| have(s) >= wanted(s) + spare && (s != "cobblestone" || pickaxe || spare == 0);
    let scaffold = match forced {
        Some(s) => s,
        None => SCAFFOLD_ITEMS.into_iter().find(|s| fits(s)).unwrap_or(SCAFFOLD_ITEMS[0]),
    };
    let mut total = needs.blocks.clone();
    if spare > 0 {
        *total.entry(scaffold.to_string()).or_default() += spare;
    }
    let mut short: Vec<Shortfall> = total
        .into_iter()
        .filter(|(i, n)| have(i) < *n)
        .map(|(item, need)| Shortfall { have: have(&item), item, need })
        .collect();
    if scaffold == "cobblestone" && spare > 0 && !pickaxe {
        short.push(Shortfall { item: "pickaxe (cobblestone scaffold drops only with one)".into(), need: 1, have: 0 });
    }
    if short.is_empty() {
        Ok(scaffold.to_string())
    } else {
        Err(short)
    }
}

/// What to carry from step `from` on: items in the order the plan first needs them, as many as
/// fit in `slots` inventory slots (the scaffold reserve comes first). Counts are totals to hold.
pub fn carry_list(plan: &Plan, from: usize, scaffold: &str, scaffold_reserve: u32, slots: u32) -> Vec<(String, u32)> {
    let used = |list: &[(String, u32)]| list.iter().map(|(i, n)| n.div_ceil(u32::from(max_stack(i)))).sum::<u32>();
    let mut list: Vec<(String, u32)> = Vec::new();
    let add = |list: &mut Vec<(String, u32)>, item: &str, n: u32| match list.iter_mut().find(|l| l.0 == item) {
        Some(l) => l.1 += n,
        None => list.push((item.to_string(), n)),
    };
    if scaffold_reserve > 0 {
        add(&mut list, scaffold, scaffold_reserve);
    }
    for st in &plan.steps[from.min(plan.steps.len())..] {
        for (item, n) in step_items(st) {
            let mut next = list.clone();
            add(&mut next, &item, n);
            if used(&next) > slots {
                return list;
            }
            list = next;
        }
    }
    list
}

#[cfg(test)]
#[path = "needs_tests.rs"]
mod tests;
