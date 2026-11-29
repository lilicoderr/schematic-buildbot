//! One call for a whole aim: `survive_until(goal)` turns the goal into what must be carried and
//! runs the gather loop, which already re-plans after deaths, lost tools and a full inventory
//! (see `run`). The Nether leg itself is a separate command (`nether`), started by a person or
//! the caller once `NetherVisit`'s materials are in hand.

use crate::survival::plan::reserve::{with_reserve, Reserve};
use crate::survival::plan::upgrade::diamond_upgrades;
use crate::survival::plan::{wanted_for, Inventory};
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

/// What the bot keeps in hand once a goal is done: cooked meat (hunted and smelted), blocks,
/// torches and, when a bow is held, arrows (feathers from chickens, flint, sticks).
pub const RESERVE: Reserve = Reserve { food: 12, blocks: 64, torches: 16, arrows: 16 };

impl Goal {
    /// The wanted lists to run one after another, each holding the earlier ones. Diamond gear
    /// goes pickaxe first, then sword, then armor, so a short supply of diamonds is spent in
    /// that order; every other goal is one stage. The reserve is part of every stage.
    pub fn stages(&self, have: &Inventory, reserve: Option<Reserve>) -> Vec<BTreeMap<String, u32>> {
        let wanted = self.wanted();
        let mut stages: Vec<BTreeMap<String, u32>> = match self {
            Goal::DiamondGear => {
                let order = diamond_upgrades(u32::MAX, &Inventory::default());
                let mut at = BTreeMap::new();
                order
                    .into_iter()
                    .map(|item| {
                        at.insert(item.to_string(), 1);
                        at.clone()
                    })
                    .collect()
            }
            _ => vec![wanted],
        };
        if let Some(r) = reserve {
            for stage in &mut stages {
                *stage = with_reserve(stage, have, r);
            }
        }
        stages
    }
}

/// Gather and make everything the goal needs, and keep the [`RESERVE`]; see [`Outcome`] for
/// how it ends.
pub fn survive_until<B: Body>(run: &mut Run<B>, goal: &Goal) -> Outcome {
    survive_with(run, goal, Some(RESERVE))
}

/// [`survive_until`] with a chosen reserve (`None`: just the goal).
pub fn survive_with<B: Body>(run: &mut Run<B>, goal: &Goal, reserve: Option<Reserve>) -> Outcome {
    let have = run.body.carried();
    let first = crate::survival::plan::early::early_stages(&have);
    for stage in first.into_iter().chain(goal.stages(&have, reserve)) {
        match run.run(&stage) {
            Outcome::Done => {}
            other => return other,
        }
    }
    Outcome::Done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::plan::plan;
    use crate::survival::run::mock::Mock;
    use crate::survival::run::State;
    use crate::world::BlockPos;

    #[test]
    fn gear_goals_are_fully_obtainable_from_nothing() {
        for goal in [Goal::IronGear, Goal::DiamondGear] {
            let p = plan(&goal.wanted(), &Inventory::default());
            assert!(p.unobtainable.is_empty(), "{goal:?}: {:?}", p.unobtainable);
            assert!(!p.tasks.is_empty());
        }
    }

    #[test]
    fn every_goal_starts_with_a_wooden_sword_after_the_pickaxe() {
        let first = crate::survival::plan::early::early_stages(&Inventory::default());
        assert!(first[0].contains_key("wooden_pickaxe") && first[0].contains_key("wooden_sword"));
        assert!(first[1].contains_key("stone_sword"));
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

    #[test]
    fn diamond_gear_is_staged_pickaxe_sword_then_armor() {
        let stages = Goal::DiamondGear.stages(&Inventory::default(), None);
        assert_eq!(stages.len(), 6);
        assert_eq!(stages[0].keys().collect::<Vec<_>>(), ["diamond_pickaxe"]);
        assert!(stages[1].contains_key("diamond_sword") && stages[1].contains_key("diamond_pickaxe"));
        assert_eq!(stages[5], Goal::DiamondGear.wanted());
        assert_eq!(Goal::IronGear.stages(&Inventory::default(), None).len(), 1);
    }

    #[test]
    fn the_reserve_is_in_every_stage_and_arrows_follow_the_bow() {
        let r = Reserve::default();
        for stage in Goal::DiamondGear.stages(&Inventory::default(), Some(r)) {
            assert!(stage["torch"] == 16 && stage["cobblestone"] == 64 && !stage.contains_key("arrow"));
        }
        let bow = Inventory::parse("bow 1").unwrap();
        assert_eq!(Goal::IronGear.stages(&bow, Some(r))[0]["arrow"], 16);
        assert!(!Goal::IronGear.stages(&bow, None)[0].contains_key("arrow"));
        assert_eq!((RESERVE.food, RESERVE.arrows), (12, 16));
        let p = plan(&Goal::IronGear.stages(&bow, Some(RESERVE))[0], &bow);
        assert!(p.unobtainable.is_empty() && p.tasks.iter().all(|t| !matches!(t.action, crate::survival::plan::Action::Manual { .. })));
    }

    fn world(p: BlockPos) -> &'static str {
        let tree = [(6, 3), (-8, 5), (3, -12), (12, 9), (-5, -6)].iter().find_map(|&(x, z)| {
            let (dx, dz) = (p.x - x, p.z - z);
            if dx == 0 && dz == 0 && (64..68).contains(&p.y) {
                return Some("oak_log");
            }
            (dx.abs() <= 1 && dz.abs() <= 1 && (68..70).contains(&p.y)).then_some("oak_leaves")
        });
        match p.y {
            _ if tree.is_some() => tree.unwrap_or("air"),
            y if y >= 64 => "air",
            63 => "grass_block",
            60..=62 => "dirt",
            48 if p.x.rem_euclid(5) == 2 && p.z.rem_euclid(5) == 2 => "coal_ore",
            y if y < -5 => "bedrock",
            _ => "stone",
        }
    }

    #[test]
    fn a_fake_run_ends_with_the_goal_and_the_reserve_in_hand() {
        let mut run = Run::new(Mock::new(world), State::default());
        run.deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(150));
        let _bound = crate::watchdog::watchdog(170);
        let goal = Goal::Build(BTreeMap::from([("stone_pickaxe".to_string(), 1)]));
        let reserve = Reserve { food: 0, blocks: 20, torches: 4, arrows: 0 };
        assert_eq!(survive_with(&mut run, &goal, Some(reserve)), Outcome::Done);
        let held = run.body.carried();
        assert!(held.tools.iter().any(|t| t.0 == "stone_pickaxe"));
        assert!(held.items.get("torch").copied().unwrap_or(0) >= 4, "{:?}", held.items);
        assert!(held.items.get("cobblestone").copied().unwrap_or(0) >= 20, "{:?}", held.items);
    }
}
