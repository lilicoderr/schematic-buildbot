//! Depth-first demand solving over a virtual inventory. `acquire` consumes the units at once, so
//! a later sub-goal cannot take them, and tasks come out in an order that can be executed.

use super::catalog::{Catalog, Method};
use super::data::{Data, Recipe, RecipeKind};
use super::graph::{Action, ManualReason, Task, TaskId};
use super::hunt::{MEATS, RAW_MEATS};
use super::manual::Rule;
use std::collections::{BTreeMap, BTreeSet};

pub type Deps = BTreeSet<TaskId>;

/// Units of an item and the task that makes them (`None`: from the starting inventory).
#[derive(Debug, Clone, Copy)]
pub struct Lot {
    pub count: u32,
    pub source: Option<TaskId>,
}

#[derive(Debug, Clone)]
pub struct OwnedTool {
    pub item: String,
    pub uses: u32,
    /// Tasks that make it (empty: from the starting inventory).
    pub made_by: Deps,
}

#[derive(Default)]
pub struct Solver {
    pub lots: BTreeMap<String, Vec<Lot>>,
    pub tools: Vec<OwnedTool>,
    /// Crafting table, furnace, smithing table that exist already, and the task that made them.
    pub stations: BTreeMap<String, Deps>,
    /// Items being produced right now (cycle guard).
    pub busy: Vec<String>,
    pub tasks: Vec<Task>,
    pub from_inventory: BTreeMap<String, u32>,
    /// Avoid mining coal (see `Options::no_coal`).
    pub no_coal: bool,
    /// Set while a pooled meat want is being met: raw meat hunts take any passive animal.
    pub pooled: bool,
}

impl Solver {
    pub fn stock(&self, item: &str) -> u32 {
        self.lots.get(item).map_or(0, |l| l.iter().map(|l| l.count).sum())
    }

    pub fn add_lot(&mut self, item: &str, count: u32, source: Option<TaskId>) {
        if count > 0 {
            self.lots.entry(item.into()).or_default().push(Lot { count, source });
        }
    }

    pub fn push(&mut self, action: Action, deps: Deps) -> TaskId {
        let id = self.tasks.len();
        self.tasks.push(Task { id, action, deps: deps.into_iter().collect() });
        id
    }

    /// Takes up to `count` units from the virtual inventory; returns what is still missing.
    pub fn take(&mut self, item: &str, mut count: u32, deps: &mut Deps) -> u32 {
        for lot in self.lots.get_mut(item).into_iter().flatten() {
            let n = lot.count.min(count);
            if n == 0 {
                continue;
            }
            lot.count -= n;
            count -= n;
            match lot.source {
                Some(id) => drop(deps.insert(id)),
                None => *self.from_inventory.entry(item.into()).or_default() += n,
            }
        }
        count
    }

    /// Consumes `count` x `item`, adding the tasks needed to have them. The item must be
    /// obtainable (`Catalog::method` is `Some`).
    pub fn acquire(&mut self, item: &str, count: u32, deps: &mut Deps) {
        let mut missing = self.take(item, count, deps);
        if missing > 0 && !self.busy.iter().any(|b| b == item) {
            self.convert_stock(item, missing);
            missing = self.take(item, missing, deps);
        }
        if missing == 0 {
            return;
        }
        let catalog = Catalog::get();
        let looping = self.busy.iter().any(|b| b == item);
        self.busy.push(item.into());
        match catalog.method(item) {
            Some(Method::Gather(source)) => self.gather(item, source, missing),
            Some(Method::Hunt(source)) => self.hunt(item, source, missing),
            Some(Method::Make(recipe)) if !looping => self.make(recipe, missing.div_ceil(recipe.count)),
            Some(Method::Manual(rule)) if !looping => self.manual(item, rule, missing),
            _ => {
                let rule = Rule { reason: ManualReason::NoSource, inputs: Vec::new(), hint: "circular requirement".into() };
                self.manual(item, &rule, missing);
            }
        }
        self.busy.pop();
        self.take(item, missing, deps);
    }

    /// Meets a pooled meat want of `count`: any cooked meat held, then the raw meat held (smelted),
    /// and only the rest is hunted, from whichever passive animal is in sight.
    pub fn acquire_meat(&mut self, count: u32) {
        let mut deps = Deps::new();
        let mut left = count;
        for kind in MEATS {
            left = self.take(kind, left, &mut deps);
        }
        for (kind, raw) in MEATS.iter().zip(RAW_MEATS) {
            let n = self.stock(raw).min(left);
            if n > 0 {
                self.acquire(kind, n, &mut deps);
                left -= n;
            }
        }
        if left > 0 {
            self.pooled = true;
            self.acquire(MEATS[0], left, &mut deps);
            self.pooled = false;
        }
    }

    fn manual(&mut self, item: &str, rule: &Rule, count: u32) {
        let mut deps = Deps::new();
        let inputs: Vec<(String, u32)> = rule.inputs.iter().map(|(i, n)| (i.clone(), n * count)).collect();
        for (input, n) in &inputs {
            self.acquire(input, *n, &mut deps);
        }
        let action = Action::Manual { item: item.into(), count, reason: rule.reason, hint: rule.hint.clone(), inputs };
        let id = self.push(action, deps);
        self.add_lot(item, count, Some(id));
    }

    /// Makes `item` from what the starting inventory already holds (ingots from a held block),
    /// even where the catalog would normally go mining.
    fn convert_stock(&mut self, item: &str, missing: u32) {
        let data = Data::get();
        let mut left = missing;
        for recipe in data.recipes.get(item).into_iter().flatten() {
            if recipe.kind == RecipeKind::Smith || left == 0 {
                continue;
            }
            let held = |s: &Self, o: &str| {
                if data.durability(o) > 0 {
                    return 0;
                }
                s.lots.get(o).map_or(0, |l| l.iter().filter(|l| l.source.is_none()).map(|l| l.count).sum())
            };
            let times = recipe
                .ingredients
                .iter()
                .map(|i| i.options.iter().filter(|o| !self.busy.iter().any(|b| b == *o)).map(|o| held(self, o)).max().unwrap_or(0) / i.count)
                .min()
                .unwrap_or(0)
                .min(left.div_ceil(recipe.count));
            if times > 0 {
                self.busy.push(item.into());
                self.make(recipe, times);
                self.busy.pop();
                left = left.saturating_sub(times * recipe.count);
            }
        }
    }

    /// Picks one item per ingredient: the one held most, else the cheapest to get. Returns the
    /// picks and how many of `times` they cover before the choice should be made again.
    fn pick(&self, recipe: &Recipe, times: u32) -> (Vec<(String, u32)>, u32) {
        let catalog = Catalog::get();
        let mut batch = times;
        let mut making: Vec<String> =
            self.busy.iter().filter(|b| !matches!(catalog.method(b), Some(Method::Gather(_) | Method::Hunt(_)))).cloned().collect();
        if self.no_coal {
            making.push("coal".into());
        }
        let picks = recipe
            .ingredients
            .iter()
            .map(|i| {
                let held = i.options.iter().copied().filter(|o| self.stock(o) >= i.count).max_by(|a, b| {
                    self.stock(a).cmp(&self.stock(b)).then(catalog.cost(b).total_cmp(&catalog.cost(a))).then(b.cmp(a))
                });
                if let Some(o) = held {
                    batch = batch.min(self.stock(o) / i.count);
                }
                let o = held.or_else(|| catalog.cheapest(&i.options, &making)).or_else(|| catalog.cheapest(&i.options, &[]));
                (o.unwrap_or(i.options[0]).to_string(), i.count)
            })
            .collect();
        (picks, batch.max(1))
    }

    /// Runs a recipe `times` times (as one or more tasks) and puts the results in the inventory.
    pub fn make(&mut self, recipe: &Recipe, mut times: u32) {
        while times > 0 {
            let (picks, batch) = self.pick(recipe, times);
            times -= batch;
            let mut deps = Deps::new();
            for (input, per) in &picks {
                self.acquire(input, per * batch, &mut deps);
            }
            let item = recipe.result.to_string();
            let action = match recipe.kind {
                RecipeKind::Craft { grid } => {
                    if grid > 2 {
                        self.station("crafting_table", &mut deps);
                    }
                    let pattern = recipe.pattern.map(String::from);
                    Action::Craft { item, per_craft: recipe.count, times: batch, table: grid > 2, inputs: picks, pattern }
                }
                RecipeKind::Smelt { ticks } => {
                    self.station("furnace", &mut deps);
                    let (fuel, fuel_count) = self.fuel(u64::from(ticks) * u64::from(batch), &mut deps);
                    Action::Smelt { item, count: batch, input: picks[0].0.clone(), fuel, fuel_count }
                }
                RecipeKind::Smith => {
                    self.station("smithing_table", &mut deps);
                    Action::Smith { item, count: batch, inputs: picks }
                }
            };
            let id = self.push(action, deps);
            self.add_lot(recipe.result, recipe.count * batch, Some(id));
        }
    }
}
