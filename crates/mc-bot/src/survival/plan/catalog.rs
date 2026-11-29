//! For every item, the cheapest way to get it. Costs are relative; every making step adds a
//! positive amount and a choice that would depend on itself is rejected, so the chosen methods
//! never form a cycle (ingot ↔ block ↔ nugget included).

use super::data::{Data, Ingredient, Recipe, RecipeKind};
use super::graph::ManualReason;
use super::hunt::{self, HuntSource};
use super::manual::{self, Rule};
use super::sources::{self, GatherSource};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const MANUAL_COST: f32 = 10_000.0;
const NO_SOURCE_COST: f32 = 100_000.0;

#[derive(Debug, Clone)]
pub enum Method {
    Gather(GatherSource),
    /// Kill animals or monsters for the drop.
    Hunt(HuntSource),
    Make(&'static Recipe),
    Manual(Rule),
}

#[derive(Debug, Default)]
pub struct Catalog {
    best: BTreeMap<&'static str, (f32, Method)>,
}

impl Catalog {
    pub fn get() -> &'static Catalog {
        static CATALOG: OnceLock<Catalog> = OnceLock::new();
        CATALOG.get_or_init(build)
    }

    /// `None`: survival never gives this item.
    pub fn method(&self, item: &str) -> Option<&Method> {
        self.best.get(item).map(|b| &b.1)
    }

    pub fn cost(&self, item: &str) -> f32 {
        self.best.get(item).map_or(f32::INFINITY, |b| b.0)
    }

    /// The cheapest of an ingredient's options that is not in `busy`.
    pub fn cheapest(&self, options: &[&'static str], busy: &[String]) -> Option<&'static str> {
        options
            .iter()
            .copied()
            .filter(|o| !busy.iter().any(|b| b == o) && self.best.contains_key(o))
            .min_by(|a, b| self.cost(a).total_cmp(&self.cost(b)).then(a.cmp(b)))
    }

    /// Does the chosen way to get `from` need `target`?
    fn depends(&self, from: &str, target: &str, seen: &mut BTreeSet<String>) -> bool {
        if from == target {
            return true;
        }
        if !seen.insert(from.to_string()) {
            return false;
        }
        match self.method(from) {
            Some(Method::Make(r)) => {
                r.ingredients.iter().any(|i| self.cheapest(&i.options, &[]).is_some_and(|o| self.depends(o, target, seen)))
            }
            Some(Method::Manual(rule)) => rule.inputs.iter().any(|(i, _)| self.depends(i, target, seen)),
            _ => false,
        }
    }

    fn make_cost(&self, r: &Recipe) -> Option<(f32, Vec<&'static str>)> {
        let mut total = 0.0;
        let mut chosen = Vec::new();
        for Ingredient { options, count } in &r.ingredients {
            let o = self.cheapest(options, &[])?;
            total += self.cost(o) * *count as f32;
            chosen.push(o);
        }
        let step = match r.kind {
            RecipeKind::Craft { grid: 2 } => 0.05,
            RecipeKind::Craft { .. } => 0.1,
            // Furnace time and fuel: charcoal for torches must not beat mining coal.
            RecipeKind::Smelt { .. } => 1.2,
            RecipeKind::Smith => 0.5,
        };
        Some((total / r.count as f32 + step, chosen))
    }

    fn offer(&mut self, item: &'static str, cost: f32, method: Method, inputs: &[&str]) -> bool {
        if cost >= self.cost(item) - 1e-4 || inputs.iter().any(|i| self.depends(i, item, &mut BTreeSet::new())) {
            return false;
        }
        self.best.insert(item, (cost, method));
        true
    }
}

fn build() -> Catalog {
    let data = Data::get();
    let mut c = Catalog::default();
    let silk = sources::silk_only();
    for (item, source) in sources::gather_sources() {
        c.best.insert(item, (source.cost, Method::Gather(source)));
    }
    for (item, source) in hunt::hunt_sources() {
        if !c.best.contains_key(item) {
            c.best.insert(item, (source.cost, Method::Hunt(source)));
        }
    }
    // Hand-work and last resorts first, so recipes that use such items can be priced.
    let mut ruled: Vec<(&'static str, Rule)> = Vec::new();
    for item in data.items.keys().copied().filter(|i| !manual::creative_only(i)) {
        let fallback = |reason, hint: &str| Rule { reason, inputs: Vec::new(), hint: hint.into() };
        if let Some(rule) = manual::known(item) {
            ruled.push((item, rule));
        } else if c.best.contains_key(item) {
            continue;
        } else if silk.contains(item) {
            let rule = fallback(ManualReason::SilkTouch, "needs a Silk Touch tool (enchanting is not automated)");
            c.best.insert(item, (MANUAL_COST, Method::Manual(rule)));
        } else if !data.recipes.contains_key(item) {
            let rule = fallback(ManualReason::NoSource, "no automated source (trading, fishing, loot, ...)");
            c.best.insert(item, (NO_SOURCE_COST, Method::Manual(rule)));
        }
    }
    loop {
        let mut changed = false;
        for (item, rule) in &ruled {
            let inputs: Vec<&str> = rule.inputs.iter().map(|i| i.0.as_str()).collect();
            let sum: f32 = rule.inputs.iter().map(|(i, n)| c.cost(i) * *n as f32).sum();
            if sum.is_finite() {
                changed |= c.offer(item, MANUAL_COST + sum, Method::Manual(rule.clone()), &inputs);
            }
        }
        for (&item, recipes) in &data.recipes {
            if manual::creative_only(item) {
                continue;
            }
            for r in recipes {
                if let Some((cost, inputs)) = c.make_cost(r) {
                    changed |= c.offer(item, cost, Method::Make(r), &inputs);
                }
            }
        }
        if !changed {
            return c;
        }
    }
}

/// For an item survival never gives: the chain down to the item that does not exist.
pub fn blocked_chain(item: &str) -> Vec<String> {
    let data = Data::get();
    let mut chain = vec![item.to_string()];
    let mut at = item.to_string();
    while !manual::creative_only(&at) {
        let next = data.recipes.get(at.as_str()).and_then(|rs| {
            rs.iter()
                .flat_map(|r| &r.ingredients)
                .filter(|i| i.options.iter().all(|o| Catalog::get().method(o).is_none()))
                .filter_map(|i| i.options.first())
                .find(|o| !chain.iter().any(|c| c == *o))
        });
        let Some(next) = next else { break };
        at = next.to_string();
        chain.push(at.clone());
    }
    chain
}
