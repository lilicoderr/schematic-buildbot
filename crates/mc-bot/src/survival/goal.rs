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
    /// Dragon run, stage 2: portal built and lit, kit for the Nether in hand (hook only).
    NetherReady,
    /// Stage 3: this many blaze rods (hook only).
    BlazeRods(u32),
    /// Stage 3: this many ender pearls (hook only).
    EnderPearls(u32),
    /// Stage 4: this many eyes of ender (hook only).
    EyesOfEnder(u32),
    /// Stage 4: stronghold found and its portal room reached (hook only).
    StrongholdPortal,
    /// Stages 5-6: the Ender Dragon dead (hook only).
    KillDragon,
    /// Speedrun: the Ender Dragon dead by the shortest route (minimal kit, see `survival::speedrun`).
    Speedrun,
}

impl Goal {
    pub fn build(schematic: &Schematic) -> Goal {
        Goal::Build(wanted_for(schematic))
    }

    /// `iron`, `diamond`, `nether` or `dragon` (the CLI's `--goal`).
    pub fn parse(name: &str) -> Option<Goal> {
        Some(match name {
            "iron" => Goal::IronGear,
            "diamond" | "stage0" | "gear" => Goal::DiamondGear,
            "nether" | "nether-portal" => Goal::NetherReady,
            "blaze-rods" => Goal::BlazeRods(7),
            "ender-pearls" => Goal::EnderPearls(12),
            "enter-end" => Goal::StrongholdPortal,
            "speedrun" => Goal::Speedrun,
            "dragon" | "kill-dragon" | "ender-dragon" => Goal::KillDragon,
            _ => return None,
        })
    }

    /// True for the goals whose last step is a dragon-run hook (see `survival::dragon`).
    pub fn has_hook(&self) -> bool {
        matches!(self, Goal::NetherReady | Goal::BlazeRods(_) | Goal::EnderPearls(_) | Goal::EyesOfEnder(_) | Goal::StrongholdPortal | Goal::KillDragon | Goal::Speedrun)
    }

    pub fn wanted(&self) -> BTreeMap<String, u32> {
        let kit = |m: &str| -> Vec<(String, u32)> {
            ["helmet", "chestplate", "leggings", "boots", "sword", "pickaxe"].iter().map(|p| (format!("{m}_{p}"), 1)).collect()
        };
        let list: Vec<(String, u32)> = match self {
            Goal::IronGear => kit("iron").into_iter().chain([("shield".to_string(), 1)]).collect(),
            Goal::DiamondGear | Goal::KillDragon => kit("diamond"),
            Goal::NetherVisit | Goal::NetherReady | Goal::BlazeRods(_) | Goal::EnderPearls(_) | Goal::EyesOfEnder(_) | Goal::StrongholdPortal => ["iron_helmet", "iron_chestplate", "iron_sword", "diamond_pickaxe", "flint_and_steel", "bucket"]
                .iter().map(|n| (n.to_string(), 1)).chain([("obsidian".to_string(), 10), ("golden_helmet".to_string(), 1)]).collect(),
            Goal::Speedrun => return crate::survival::speedrun::kit::wanted(),
            Goal::Build(map) => return map.clone(),
        };
        list.into_iter().collect()
    }
}

/// What the bot keeps in hand once a goal is done: cooked meat (hunted and smelted), blocks,
/// torches and, when a bow is held, arrows (feathers from chickens, flint, sticks).
pub const RESERVE: Reserve = Reserve { food: 12, blocks: 64, torches: 16, arrows: 16 };

/// What must be worn and carried before cave and diamond depth: an iron kit (pickaxe, sword,
/// helmet, chestplate and leggings make 13 armor points, at least `readiness::MIN_ARMOR`) and a
/// shield. Torches, blocks and food come with the reserve.
pub const READY_KIT: [&str; 6] = ["iron_pickaxe", "iron_sword", "iron_helmet", "iron_chestplate", "iron_leggings", "shield"];

impl Goal {
    /// The wanted lists to run one after another, each holding the earlier ones. Diamond gear
    /// goes pickaxe first, then sword, then armor, so a short supply of diamonds is spent in
    /// that order; every other goal is one stage. The reserve is part of every stage.
    pub fn stages(&self, have: &Inventory, reserve: Option<Reserve>) -> Vec<BTreeMap<String, u32>> {
        let wanted = self.wanted();
        let mut stages: Vec<BTreeMap<String, u32>> = match self {
            Goal::DiamondGear | Goal::KillDragon => {
                // the readiness gate comes first and is held by every later stage
                let mut at: BTreeMap<String, u32> = READY_KIT.iter().map(|i| (i.to_string(), 1)).collect();
                let mut out = vec![at.clone()];
                for item in diamond_upgrades(u32::MAX, &Inventory::default()) {
                    at.insert(item.to_string(), 1);
                    out.push(at.clone());
                }
                out
            }
            Goal::Speedrun => crate::survival::speedrun::kit::stages(),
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
    run.gates = crate::survival::run::readiness::Gates::ON;
    let reserve = if matches!(goal, Goal::Speedrun) { crate::survival::speedrun::kit::RESERVE } else { RESERVE };
    survive_with(run, goal, Some(reserve))
}

/// [`survive_until`] with a chosen reserve (`None`: just the goal).
pub fn survive_with<B: Body>(run: &mut Run<B>, goal: &Goal, reserve: Option<Reserve>) -> Outcome {
    let have = crate::survival::run::body::owned(&run.body);
    // goals without the early order keep their stages as made before any step ran
    let early = crate::survival::run::early_order::applies(goal);
    // with the early order only the wooden tools come before the bed step; stone tools follow it
    let first = if early { crate::survival::plan::early::wooden_stages(&have) } else { crate::survival::plan::early::early_stages(&have) };
    let up_front = if early { Vec::new() } else { goal.stages(&have, reserve) };
    run.prepare = early;
    if early {
        // twenty logs first, before any tool is crafted (fewer when no more trees are reachable)
        if let Err(stop) = crate::survival::run::early_order::logs_step(run, crate::survival::run::early_order::STEP_LIMIT) {
            return stop;
        }
    }
    for stage in first {
        match run.run(&stage) {
            Outcome::Done => {}
            other => return other,
        }
    }
    // the wooden sword is part of the first stage: when it did not come out of it, it is made again
    // before the bed step (a sword is never left for later)
    if early && !crate::survival::run::early_order::sword_held(&run.body.carried()) {
        run.say("early order: no wooden sword after the wooden stage: making it again");
        let sword = BTreeMap::from([("wooden_sword".to_string(), 1)]);
        match run.run(&sword) {
            Outcome::Interrupted(why) => return Outcome::Interrupted(why),
            other => run.say(format!("early order: wooden sword: {other:?}")),
        }
    }
    let stages = if early {
        // the early order (bed, cooked meat) before the goal's own stages; see `early_order`
        if let Err(stop) = crate::survival::run::early_order::run_early(run, goal) {
            return stop;
        }
        for stage in crate::survival::plan::early::after_bed_stages(&run.body.carried()) {
            match run.run(&stage) {
                Outcome::Done => {}
                other => return other,
            }
        }
        goal.stages(&run.body.carried(), reserve)
    } else {
        up_front
    };
    for stage in stages {
        match run.run(&stage) {
            Outcome::Done => {}
            other => return other,
        }
    }
    if goal.has_hook() {
        return crate::survival::dragon::run_stage(run, goal);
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
    fn goal_names_parse_and_dragon_goals_have_hooks() {
        assert!(matches!(Goal::parse("iron"), Some(Goal::IronGear)));
        assert!(matches!(Goal::parse("diamond"), Some(Goal::DiamondGear)));
        assert!(matches!(Goal::parse("nether"), Some(Goal::NetherReady)));
        assert!(matches!(Goal::parse("dragon"), Some(Goal::KillDragon)));
        // the names scripts/stages/stages.py passes
        assert!(matches!(Goal::parse("blaze-rods"), Some(Goal::BlazeRods(7))));
        assert!(matches!(Goal::parse("ender-pearls"), Some(Goal::EnderPearls(12))));
        assert!(matches!(Goal::parse("enter-end"), Some(Goal::StrongholdPortal)));
        for n in ["stage0", "gear", "nether-portal", "kill-dragon", "ender-dragon"] {
            assert!(Goal::parse(n).is_some(), "{n}");
        }
        assert!(Goal::parse("moon").is_none());
        assert!(Goal::KillDragon.has_hook() && Goal::BlazeRods(7).has_hook());
        assert!(!Goal::IronGear.has_hook() && !Goal::NetherVisit.has_hook());
    }

    #[test]
    fn dragon_stage_goals_gather_their_kit_first() {
        assert!(Goal::NetherReady.wanted().contains_key("flint_and_steel"));
        assert_eq!(Goal::KillDragon.stages(&Inventory::default(), None).len(), 7);
        assert_eq!(Goal::BlazeRods(7).stages(&Inventory::default(), None).len(), 1);
    }

    #[test]
    fn nether_ready_plan_includes_flint_and_steel_when_fire_is_missing() {
        use crate::survival::nether::obsidian::fire_needs;
        assert_eq!(fire_needs(0, 0, 0).iron_ingots, 1);
        let p = plan(&Goal::NetherReady.wanted(), &Inventory::default());
        let text = format!("{:?}", p.tasks);
        assert!(text.contains("flint_and_steel"), "{text}");
        assert!(text.contains("flint"), "flint comes from gravel");
        let mut kit = Inventory::default();
        kit.add("flint_and_steel", 1, None);
        assert!(!format!("{:?}", plan(&Goal::NetherReady.wanted(), &kit).tasks).contains("flint_and_steel"));
    }

    #[test]
    fn unfinished_stages_say_not_implemented() {
        use crate::survival::dragon;
        let mut run = Run::new(Mock::new(world), State::default());
        for goal in [Goal::EyesOfEnder(12), Goal::StrongholdPortal, Goal::KillDragon] {
            let out = dragon::run_stage(&mut run, &goal);
            assert!(matches!(out, Outcome::NotImplemented(ref m) if !m.is_empty()), "{goal:?}: {out:?}");
        }
        // pearls have a module now: with no gold and no endermen about there is no way to get them
        assert!(matches!(dragon::run_stage(&mut run, &Goal::EnderPearls(12)), Outcome::Stuck(_)));
        // the portal stage needs hands that can work near lava, which the mock body lacks
        assert!(matches!(dragon::run_stage(&mut run, &Goal::NetherReady), Outcome::NeedsPerson(_)));
        assert_eq!(dragon::run_stage(&mut run, &Goal::IronGear), Outcome::Done);
    }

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
    fn diamond_gear_is_staged_readiness_then_pickaxe_sword_and_armor() {
        let stages = Goal::DiamondGear.stages(&Inventory::default(), None);
        assert_eq!(stages.len(), 7);
        assert_eq!(stages[0].keys().cloned().collect::<std::collections::BTreeSet<_>>(), READY_KIT.iter().map(|s| s.to_string()).collect());
        assert!(stages[1].contains_key("diamond_pickaxe") && !stages[1].contains_key("diamond_sword"));
        assert!(stages[2].contains_key("diamond_sword") && stages[2].contains_key("diamond_pickaxe"));
        // every stage after the gate holds the gate
        assert!(stages[1..].iter().all(|s| READY_KIT.iter().all(|k| s.contains_key(*k))));
        assert!(Goal::DiamondGear.wanted().keys().all(|k| stages[6].contains_key(k)));
        assert_eq!(Goal::IronGear.stages(&Inventory::default(), None).len(), 1);
    }

    #[test]
    fn the_gate_stage_is_obtainable_and_gives_ten_armor_points() {
        let stage = &Goal::DiamondGear.stages(&Inventory::default(), Some(RESERVE))[0];
        let p = plan(stage, &Inventory::default());
        assert!(p.unobtainable.is_empty(), "{:?}", p.unobtainable);
        let armor: u32 = READY_KIT.iter().filter_map(|k| crate::survival::combat::gear::armor_piece(k)).map(|a| a.1).sum();
        assert!(armor >= crate::survival::run::readiness::MIN_ARMOR, "{armor}");
        assert!(stage["torch"] == 16 && stage["cobblestone"] == 64 && stage["cooked_beef"] >= 5);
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
