//! One call for a whole aim: `survive_until(goal)` turns the goal into what must be carried and
//! runs the gather loop, which already re-plans after deaths, lost tools and a full inventory
//! (see `run`). The Nether leg itself is a separate command (`nether`), started by a person or
//! the caller once `NetherVisit`'s materials are in hand.

use crate::survival::plan::wanted_for;
use crate::survival::run::{Body, Outcome, Run};
use crate::schematic::Schematic;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub enum Goal {
    IronGear,
    DiamondGear,
    /// Everything for a portal and a safe visit: obsidian, fire, a pickaxe and an iron kit.
    NetherVisit,
    /// The materials of a blueprint.
    Build(BTreeMap<String, u32>),
}

impl Goal {
    pub fn build(schematic: &Schematic) -> Goal {
        Goal::Build(wanted_for(schematic))
    }

    pub fn wanted(&self) -> BTreeMap<String, u32> {
        let kit = |m: &str| -> Vec<(String, u32)> {
            ["helmet", "chestplate", "leggings", "boots", "sword", "pickaxe"].iter().map(|p| (format!("{m}_{p}"), 1)).collect()
        };
        let list: Vec<(String, u32)> = match self {
            Goal::IronGear => kit("iron").into_iter().chain([("shield".to_string(), 1)]).collect(),
            Goal::DiamondGear => kit("diamond"),
            Goal::NetherVisit => ["iron_helmet", "iron_chestplate", "iron_sword", "diamond_pickaxe", "flint_and_steel", "bucket"]
                .iter().map(|n| (n.to_string(), 1)).chain([("obsidian".to_string(), 10), ("golden_helmet".to_string(), 1)]).collect(),
            Goal::Build(map) => return map.clone(),
        };
        list.into_iter().collect()
    }
}

/// Gather and make everything the goal needs; see [`Outcome`] for how it ends.
pub fn survive_until<B: Body>(run: &mut Run<B>, goal: &Goal) -> Outcome {
    run.run(&goal.wanted())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::plan::{plan, Inventory};

    #[test]
    fn gear_goals_are_fully_obtainable_from_nothing() {
        for goal in [Goal::IronGear, Goal::DiamondGear] {
            let p = plan(&goal.wanted(), &Inventory::default());
            assert!(p.unobtainable.is_empty(), "{goal:?}: {:?}", p.unobtainable);
            assert!(!p.tasks.is_empty());
        }
    }

    #[test]
    fn a_goal_is_planned_again_after_losing_everything() {
        let wanted = Goal::IronGear.wanted();
        let mut kit = Inventory::default();
        for (item, n) in &wanted {
            kit.add(item, *n, None);
        }
        assert!(plan(&wanted, &kit).tasks.is_empty());
        // death: the kit is gone, the plan is the whole job again
        assert!(!plan(&wanted, &Inventory::default()).tasks.is_empty());
    }

    #[test]
    fn nether_visit_needs_fire_and_obsidian_and_a_build_goal_is_its_list() {
        let w = Goal::NetherVisit.wanted();
        assert_eq!(w.get("obsidian"), Some(&10));
        assert!(w.contains_key("flint_and_steel") && w.contains_key("golden_helmet"));
        let own = BTreeMap::from([("dirt".to_string(), 3)]);
        assert_eq!(Goal::Build(own.clone()).wanted(), own);
    }
}
