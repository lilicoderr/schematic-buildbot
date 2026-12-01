//! Planning anew from what the bot has, and naming what the plan says.

use super::body::Body;
use super::ctx::Run;
use super::runner::Outcome;
use crate::survival::plan::{plan, Action, Inventory, SurvivalPlan};
use std::collections::BTreeMap;

impl<B: Body> Run<B> {
    pub fn current_plan(&self, wanted: &BTreeMap<String, u32>) -> SurvivalPlan {
        let mut have: Inventory = self.woods.as_oak(super::body::owned(&self.body));
        for (_, items) in &self.state.chests {
            for (item, &n) in items.iter().filter(|i| *i.1 > 0) {
                have.add(item, n, None);
            }
        }
        let mut wanted = wanted.clone();
        if let Some(meal) = self.food_first() {
            // starving with game in sight: that meal before anything else
            wanted = meal;
        }
        if let Some(meal) = self.stock_first(&wanted) {
            // going underground with too little food: stock up first
            wanted = meal;
        }
        // a pooled meat want already counts the raw meat held and cooks what it needs, so the
        // per-kind wish is left out then (it would count the same meat twice)
        if let Some((cooked, n)) = self.food_wants().filter(|_| !wanted.contains_key(crate::survival::plan::hunt::MEAT)) {
            // raw meat in the bag: have it cooked rather than carry it. Cooking what is held is
            // not a reason to hunt for more, so this only raises the wish up to what is held.
            let held = have.items.get(&cooked).copied().unwrap_or(0);
            let wish = wanted.entry(cooked).or_default();
            *wish = (*wish).max(n + held);
        }
        if let Some((pick, n)) = super::care::spare_pickaxe(&have) {
            // nearly spent pickaxes do not count: a whole spare is made before one breaks
            have.tools.retain(|t| !(t.0.ends_with("_pickaxe") && super::care::worn_out(&t.0, t.1)));
            let wish = wanted.entry(pick.to_string()).or_default();
            *wish = (*wish).max(n);
        }
        for s in self.stations_near() {
            have.add(&s, 1, None);
            // a placed station is not one of the wanted ones
            if let Some(n) = wanted.get_mut(&s) {
                *n += 1;
            }
        }
        plan(&wanted, &have)
    }
}

pub(super) fn kind(a: &Action) -> &'static str {
    match a {
        Action::Gather { .. } => "gather",
        Action::Craft { .. } => "craft",
        Action::Smelt { .. } => "smelt",
        Action::Smith { .. } => "smith",
        Action::Hunt { .. } => "hunt",
        Action::Manual { .. } => "manual",
    }
}

pub(super) fn leftover(plan: &SurvivalPlan) -> Outcome {
    let mut left: Vec<String> = plan.tasks.iter()
        .map(|t| t.action.output())
        .map(|(item, n)| format!("{n} x {item}"))
        .collect();
    left.extend(plan.unobtainable.iter().map(|b| format!("{} x {} (unobtainable)", b.count, b.item)));
    if left.is_empty() { Outcome::Done } else { Outcome::NeedsPerson(left) }
}
