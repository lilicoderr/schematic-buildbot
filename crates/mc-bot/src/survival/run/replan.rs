//! Planning anew from what the bot has, and naming what the plan says.

use super::body::Body;
use super::ctx::Run;
use super::runner::Outcome;
use crate::survival::nether::dimension::Dim;
use crate::survival::plan::{plan, Action, Inventory, SurvivalPlan};
use std::collections::BTreeMap;

impl<B: Body> Run<B> {
    /// The planner's inputs: what the bot holds (and the chests) and what it wants now.
    pub fn plan_input(&self, wanted: &BTreeMap<String, u32>) -> (BTreeMap<String, u32>, Inventory) {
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
        if let Some((cooked, n)) = self.food_wants() {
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
        (wanted, have)
    }

    pub fn current_plan(&self, wanted: &BTreeMap<String, u32>) -> SurvivalPlan {
        let (wanted, have) = self.plan_input(wanted);
        let (wanted, _) = self.without_hunts(wanted, &have);
        plan(&wanted, &have)
    }

    /// In the Nether and the End no hunt can be made (every animal and monster of the hunt table
    /// is an overworld one): the wanted items whose own plan needs a hunt are left out, and the
    /// goal goes on with what the bot carries. Returns the kept wants and the left-out names.
    pub fn without_hunts(&self, wanted: BTreeMap<String, u32>, have: &Inventory) -> (BTreeMap<String, u32>, Vec<String>) {
        let no_hunts_here = matches!(self.body.dimension(), Some(Dim::Nether | Dim::End));
        if !no_hunts_here && self.no_prey.is_empty() {
            return (wanted, Vec::new());
        }
        let mut kept = BTreeMap::new();
        let mut left = Vec::new();
        for (item, n) in wanted {
            let alone = plan(&BTreeMap::from([(item.clone(), n)]), have);
            // a want is left out when its plan needs a hunt that cannot be made here, or a food
            // animal that was looked for in vain (`no_prey`): the goal goes on with the rest
            let hunt_blocked = alone.tasks.iter().any(|t| match &t.action {
                Action::Hunt { item: prey, .. } => no_hunts_here || self.no_prey.contains(prey),
                _ => false,
            });
            if hunt_blocked {
                left.push(item);
            } else {
                kept.insert(item, n);
            }
        }
        (kept, left)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::nether::dimension::Dim;
    use crate::survival::run::mock::Mock;
    use crate::survival::run::State;
    use crate::world::BlockPos;

    fn stone(_: BlockPos) -> &'static str {
        "stone"
    }

    fn run_in(dim: Option<Dim>) -> Run<Mock> {
        let mut m = Mock::new(stone);
        m.dim = dim;
        Run::new(m, State::default())
    }

    #[test]
    fn in_the_nether_the_bow_and_its_arrows_plan_no_overworld_hunt() {
        let wanted = BTreeMap::from([("arrow".to_string(), 64), ("bow".to_string(), 1)]);
        let r = run_in(Some(Dim::Nether));
        let p = r.current_plan(&wanted);
        assert!(!p.tasks.iter().any(|t| matches!(t.action, Action::Hunt { .. })), "a hunt planned in the Nether");
        let (kept, left) = r.without_hunts(wanted.clone(), &Inventory::default());
        assert!(kept.is_empty() && left.contains(&"arrow".to_string()), "kept {kept:?} left {left:?}");
    }

    #[test]
    fn in_the_overworld_hunts_stay_planned() {
        let wanted = BTreeMap::from([("arrow".to_string(), 16)]);
        let r = run_in(Some(Dim::Overworld));
        let (kept, left) = r.without_hunts(wanted.clone(), &Inventory::default());
        assert!(left.is_empty() && kept == wanted);
        assert!(r.current_plan(&wanted).tasks.iter().any(|t| matches!(t.action, Action::Hunt { .. })));
    }
}
