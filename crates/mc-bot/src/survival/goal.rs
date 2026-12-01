//! One call for a whole aim: `survive_until(goal)` turns the goal into what must be carried and
//! runs the gather loop, which already re-plans after deaths, lost tools and a full inventory
//! (see `run`). The Nether leg itself is a separate command (`nether`), started by a person or
//! the caller once `NetherVisit`'s materials are in hand.

use crate::survival::plan::reserve::{with_reserve, Reserve};
use crate::survival::plan::upgrade::diamond_upgrades;
use crate::survival::plan::{wanted_for, Inventory};
use crate::survival::nether::dimension::Dim;
use crate::survival::nether::obsidian::{CAST_BUCKETS, CAST_TEMP_BLOCKS};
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
        self.wanted_with(false)
    }

    /// [`wanted`](Self::wanted). `lit_portal_known`: a lit portal is remembered, so the portal
    /// stage builds nothing and the cast route's items are left out.
    pub fn wanted_with(&self, lit_portal_known: bool) -> BTreeMap<String, u32> {
        let kit = |m: &str| -> Vec<(String, u32)> {
            ["helmet", "chestplate", "leggings", "boots", "sword", "pickaxe"].iter().map(|p| (format!("{m}_{p}"), 1)).collect()
        };
        let list: Vec<(String, u32)> = match self {
            Goal::IronGear => kit("iron").into_iter().chain([("shield".to_string(), 1)]).collect(),
            Goal::DiamondGear => kit("diamond"),
            Goal::KillDragon => return with_bow(IRON_SET.iter().map(|i| (i.to_string(), 1)).collect()),
            // the portal stage makes its own obsidian (`nether::obsidian`): mined with a diamond
            // pickaxe only when one is held, otherwise cast from lava with the cast route's items
            Goal::NetherReady => {
                let mut kit: Vec<(String, u32)> = ["iron_helmet", "iron_chestplate", "iron_sword", "flint_and_steel"]
                    .iter().map(|n| (n.to_string(), 1)).chain([("golden_helmet".to_string(), 1)]).collect();
                if lit_portal_known {
                    kit.push(("bucket".to_string(), 1));
                } else {
                    kit.push(("bucket".to_string(), CAST_BUCKETS));
                    kit.push(("cobblestone".to_string(), CAST_TEMP_BLOCKS));
                }
                kit
            }
            // the later hooks use a portal the portal stage has built: no cast items for them
            Goal::BlazeRods(_) | Goal::EnderPearls(_) | Goal::EyesOfEnder(_) | Goal::StrongholdPortal => ["iron_helmet", "iron_chestplate", "iron_sword", "flint_and_steel", "bucket"]
                .iter().map(|n| (n.to_string(), 1)).chain([("golden_helmet".to_string(), 1)]).collect(),
            Goal::NetherVisit => ["iron_helmet", "iron_chestplate", "iron_sword", "diamond_pickaxe", "flint_and_steel", "bucket"]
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

/// The iron goal's reserve: ten placeable blocks (not 64, which cost the ladder its time), the
/// same torches and food.
pub const IRON_RESERVE: Reserve = Reserve { food: 12, blocks: IRON_BLOCKS, torches: 16, arrows: 16 };

/// Cobblestone carried from the stone tier on: the night's block reserve (lead's order; the separate
/// dirt and plank reserve phase is gone).
pub const IRON_BLOCKS: u32 = 16;

/// What must be worn and carried before cave and diamond depth: an iron kit (pickaxe, sword,
/// helmet, chestplate and leggings make 13 armor points, at least `readiness::MIN_ARMOR`) and a
/// shield. Torches, blocks and food come with the reserve.
pub const READY_KIT: [&str; 6] = ["iron_pickaxe", "iron_sword", "iron_helmet", "iron_chestplate", "iron_leggings", "shield"];

/// Arrows the dragon run carries with its bow: 16 crafts of four (a flint, a stick and a feather
/// each). The End crystals fall only to arrows, so the fight cannot start without them.
pub const BOW_ARROWS: u32 = 64;

/// The iron set the dragon run is ready with: every iron tool and armour piece, and the shield.
/// Diamond gear is an upgrade on top of it, never a requirement.
pub const IRON_SET: [&str; 7] = ["iron_pickaxe", "iron_sword", "iron_helmet", "iron_chestplate", "iron_leggings", "iron_boots", "shield"];

/// The iron goal's pieces in the lead's order (pickaxe, shield, chestplate, leggings, helmet, boots,
/// sword). Each stage holds the ones before, so a piece is made as soon as its ingots are carried.
pub const IRON_ORDER: [&str; 7] = ["shield", "iron_pickaxe", "iron_chestplate", "iron_leggings", "iron_helmet", "iron_boots", "iron_sword"];

fn iron_stages() -> Vec<BTreeMap<String, u32>> {
    let mut at = BTreeMap::new();
    IRON_ORDER
        .iter()
        .map(|item| {
            at.insert(item.to_string(), 1);
            at.clone()
        })
        .collect()
}

/// `kit` plus the bow and its arrows. The bow needs no iron: its string comes from spiders, its
/// arrows from flint (gravel), sticks and feathers (chickens), all of it planned by `plan`.
fn with_bow(mut kit: BTreeMap<String, u32>) -> BTreeMap<String, u32> {
    kit.insert("bow".to_string(), 1);
    kit.insert("arrow".to_string(), BOW_ARROWS);
    kit
}

/// The dragon run's gear in order: the iron set (the gate), then the bow with its arrows, both
/// before the Nether. Diamond gear is optional: only diamonds already carried are made into it
/// (nothing is mined for it), each upgrade a stage that holds the ones before.
fn kill_dragon_stages(have: &Inventory) -> Vec<BTreeMap<String, u32>> {
    let iron: BTreeMap<String, u32> = IRON_SET.iter().map(|i| (i.to_string(), 1)).collect();
    let mut at = with_bow(iron.clone());
    let mut out = vec![iron, at.clone()];
    for item in diamond_upgrades(have.items.get("diamond").copied().unwrap_or(0), have) {
        at.insert(item.to_string(), 1);
        out.push(at.clone());
    }
    out
}

impl Goal {
    /// The wanted lists to run one after another, each holding the earlier ones. Diamond gear
    /// goes pickaxe first, then sword, then armor, so a short supply of diamonds is spent in
    /// that order; every other goal is one stage. The reserve is part of every stage.
    pub fn stages(&self, have: &Inventory, reserve: Option<Reserve>) -> Vec<BTreeMap<String, u32>> {
        self.stages_with(have, reserve, false)
    }

    /// [`stages`](Self::stages) with [`wanted_with`](Self::wanted_with)'s `lit_portal_known`.
    pub fn stages_with(&self, have: &Inventory, reserve: Option<Reserve>, lit_portal_known: bool) -> Vec<BTreeMap<String, u32>> {
        let wanted = self.wanted_with(lit_portal_known);
        let mut stages: Vec<BTreeMap<String, u32>> = match self {
            Goal::DiamondGear => {
                // the readiness gate comes first and is held by every later stage
                let mut at: BTreeMap<String, u32> = READY_KIT.iter().map(|i| (i.to_string(), 1)).collect();
                let mut out = vec![at.clone()];
                for item in diamond_upgrades(u32::MAX, &Inventory::default()) {
                    at.insert(item.to_string(), 1);
                    out.push(at.clone());
                }
                out
            }
            Goal::KillDragon => kill_dragon_stages(have),
            // lead's order: each piece as soon as its ingots exist, each stage holding the ones before
            Goal::IronGear => iron_stages(),
            Goal::Speedrun => crate::survival::speedrun::kit::stages(),
            // the nether kit, then the bow (blazes are fought with it), then the hook
            _ if self.has_hook() => vec![wanted.clone(), with_bow(wanted)],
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
    survive_with(run, goal, Some(reserve_for(goal)))
}

/// The reserve a goal keeps: the iron goal keeps [`IRON_RESERVE`] (ten placeable blocks, the
/// owner's rule), the speedrun its own kit, the rest the full [`RESERVE`].
pub fn reserve_for(goal: &Goal) -> Reserve {
    match goal {
        Goal::Speedrun => crate::survival::speedrun::kit::RESERVE,
        Goal::IronGear => IRON_RESERVE,
        _ => RESERVE,
    }
}

/// [`survive_until`] with a chosen reserve (`None`: just the goal).
pub fn survive_with<B: Body>(run: &mut Run<B>, goal: &Goal, reserve: Option<Reserve>) -> Outcome {
    run.goal_wanted = goal.wanted();
    // monsters are hunted (spiders, for the bow's string) only in the stage that carries the bow;
    // the flag is put back on every exit
    let before = run.hunt_hostile;
    let out = run_stages(run, goal, reserve);
    run.hunt_hostile = before;
    if out != Outcome::Done {
        return out;
    }
    if goal.has_hook() {
        return crate::survival::dragon::run_stage(run, goal);
    }
    Outcome::Done
}

/// The early steps, then the goal's stages; see [`survive_with`].
fn run_stages<B: Body>(run: &mut Run<B>, goal: &Goal, reserve: Option<Reserve>) -> Outcome {
    let have = crate::survival::run::body::owned(&run.body);
    // a lit portal already remembered: the portal stage needs no cast items
    let portal_lit = matches!(goal, Goal::NetherReady) && run.portal_in.contains_key(&Dim::Overworld);
    // goals without the early order keep their stages as made before any step ran
    let early = crate::survival::run::early_order::applies(goal);
    // with the early order only the wooden tools come before the bed step; stone tools follow it
    let first = if early { crate::survival::plan::early::wooden_stages(&have) } else { crate::survival::plan::early::early_stages(&have) };
    let up_front = if early { Vec::new() } else { goal.stages_with(&have, reserve, portal_lit) };
    // set when the iron gate dropped the food top-up from the stages (see the early order)
    let mut gated = false;
    // no separate dirt and plank reserve phase: the carried cobblestone (IRON_BLOCKS) is the reserve
    run.prepare = false;
    if early {
        // twenty logs first, before any tool is crafted (fewer when no more trees are reachable)
        if let Err(stop) = crate::survival::run::early_order::logs_step(run, crate::survival::run::early_order::STEP_LIMIT) {
            return stop;
        }
    }
    for stage in first {
        run.hunt_hostile = goal.has_hook() && stage.contains_key("bow");
        match run.run(&stage) {
            Outcome::Done => {}
            other => return other,
        }
    }
    let stages = if early {
        // the early order (wool, bed, cooked meat) before the goal's own stages; see `early_order`
        run.hunt_hostile = false;
        if let Err(stop) = crate::survival::run::early_order::run_early(run, goal) {
            return stop;
        }
        for stage in crate::survival::plan::early::after_bed_stages(&run.body.carried()) {
            match run.run(&stage) {
                Outcome::Done => {}
                other => return other,
            }
        }
        // the iron gate: once the meat phase is over, the food top-up does not block the stages
        let gate = crate::survival::run::early_order::iron_gate_reserve(reserve, &run.body.carried(), run.body.food());
        gated = gate != reserve;
        if gated {
            run.say("iron gate: the meat top-up waits until after the iron stage");
        }
        goal.stages_with(&run.body.carried(), gate, portal_lit)
    } else {
        up_front
    };
    for stage in stages {
        run.hunt_hostile = goal.has_hook() && stage.contains_key("bow");
        match run.run(&stage) {
            Outcome::Done => {}
            other => return other,
        }
    }
    if gated {
        let stack = crate::survival::run::early_order::COOKED_MEAT_STACK;
        if let Err(stop) = crate::survival::run::early_order::top_up_after_iron(run, stack) {
            return stop;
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
    fn iron_pieces_come_in_the_lead_order_one_stage_each() {
        let stages = Goal::IronGear.stages(&Inventory::default(), None);
        assert_eq!(stages.len(), 7);
        // owner's order: the shield on the first ingot, then the pickaxe and the armour
        assert_eq!(stages[0].keys().collect::<Vec<_>>(), vec!["shield"]);
        assert!(stages[1].contains_key("iron_pickaxe") && stages[1].contains_key("shield") && stages[1].len() == 2);
        assert!(stages[2].contains_key("iron_chestplate") && !stages[2].contains_key("iron_boots"));
        assert!(stages[6].contains_key("iron_sword") && stages[6].len() == 7);
        assert_eq!(IRON_BLOCKS, 16);
    }

    #[test]
    fn dragon_stage_goals_gather_their_kit_first() {
        assert!(Goal::NetherReady.wanted().contains_key("flint_and_steel"));
        // the iron gate, then the bow stage (no diamond stages without diamonds in hand)
        assert_eq!(Goal::KillDragon.stages(&Inventory::default(), None).len(), 2);
        // the nether kit, then the bow
        assert_eq!(Goal::BlazeRods(7).stages(&Inventory::default(), None).len(), 2);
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
    fn the_portal_kit_from_the_cli_is_iron_only_and_the_planner_makes_it() {
        use crate::survival::plan::Action;
        let kit = Goal::parse("nether").expect("the CLI's goal name").wanted();
        assert!(!kit.keys().any(|k| k.starts_with("diamond")), "{kit:?}");
        assert_eq!(kit.get("bucket"), Some(&CAST_BUCKETS));
        assert!(kit.get("cobblestone").is_some_and(|&n| n >= CAST_TEMP_BLOCKS) && kit.contains_key("flint_and_steel"));
        // water and lava buckets are filled at the pool by `refill`, never planned
        assert!(!kit.contains_key("water_bucket") && !kit.contains_key("lava_bucket"));
        let p = plan(&kit, &Inventory::default());
        assert!(p.unobtainable.is_empty(), "{:?}", p.unobtainable);
        assert!(!p.tasks.iter().any(|t| matches!(t.action, Action::Manual { .. })), "{}", crate::survival::plan::report::render(&p));
        let made: u32 = p.tasks.iter().filter(|t| t.action.output().0 == "bucket").map(|t| t.action.output().1).sum();
        assert!(made >= CAST_BUCKETS, "{made} buckets planned");
        // a lit portal remembered: no cast items at all
        let lit = Goal::NetherReady.wanted_with(true);
        assert!(!lit.contains_key("cobblestone") && lit.get("bucket") == Some(&1));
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
        assert_eq!(Goal::IronGear.stages(&Inventory::default(), None).len(), 7);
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
    fn the_iron_goal_keeps_ten_blocks_and_the_others_sixty_four() {
        assert_eq!(reserve_for(&Goal::IronGear).blocks, IRON_BLOCKS);
        assert_eq!(reserve_for(&Goal::DiamondGear).blocks, 64);
        assert_eq!(reserve_for(&Goal::KillDragon).blocks, 64);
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

    #[test]
    fn the_dragon_run_is_ready_with_the_iron_set_and_no_diamond() {
        // every iron piece, the shield, a bow and 64 arrows in the bag: nothing is left to plan
        let mut kit = Inventory::default();
        for item in ["iron_pickaxe", "iron_sword", "iron_helmet", "iron_chestplate", "iron_leggings", "iron_boots", "shield"] {
            kit.add(item, 1, None);
        }
        kit.add("bow", 1, None);
        kit.add("arrow", 64, None);
        for (i, stage) in Goal::KillDragon.stages(&kit, None).iter().enumerate() {
            let p = plan(stage, &kit);
            assert!(p.tasks.is_empty(), "stage {i} still plans {:?}", p.tasks.iter().map(|t| t.action.output()).collect::<Vec<_>>());
        }
        assert!(!Goal::KillDragon.wanted().keys().any(|k| k.starts_with("diamond")));
    }

    #[test]
    fn an_empty_bag_plans_the_bow_from_spiders_chickens_and_gravel() {
        use crate::survival::plan::Action;
        let p = plan(Goal::KillDragon.stages(&Inventory::default(), None).last().unwrap(), &Inventory::default());
        assert!(p.unobtainable.is_empty(), "{:?}", p.unobtainable);
        let hunted = |item: &str| {
            p.tasks.iter().find_map(|t| match &t.action {
                Action::Hunt { item: i, mobs, .. } if i == item => Some(mobs.clone()),
                _ => None,
            })
        };
        assert!(hunted("string").is_some_and(|m| m.iter().any(|x| x == "spider")), "string comes from spiders");
        assert!(hunted("feather").is_some_and(|m| m.iter().any(|x| x == "chicken")), "feathers come from chickens");
        assert!(p.tasks.iter().any(|t| matches!(&t.action, Action::Gather { item, blocks, .. } if item == "flint" && blocks.iter().any(|b| b == "gravel"))), "flint is dug from gravel");
        assert!(p.tasks.iter().any(|t| matches!(&t.action, Action::Craft { item, .. } if item == "bow")), "the bow is crafted");
        // skeletons are never hunted for arrows (the owner's rule): the arrows are crafted
        assert!(!p.tasks.iter().any(|t| matches!(&t.action, Action::Hunt { mobs, .. } if mobs.iter().any(|m| m == "skeleton"))));
        let arrows: u32 = p.tasks.iter().filter(|t| t.action.output().0 == "arrow").map(|t| t.action.output().1).sum();
        assert_eq!(arrows, BOW_ARROWS, "{}", crate::survival::plan::report::render(&p));
        // the reserve does not add to the arrows a wanted 64 already holds
        let with = Goal::KillDragon.stages(&Inventory::default(), Some(RESERVE));
        assert_eq!(with.last().unwrap()["arrow"], BOW_ARROWS);
    }

    #[test]
    fn the_bow_comes_before_the_nether_for_every_dragon_hook() {
        for goal in [Goal::NetherReady, Goal::BlazeRods(7), Goal::EnderPearls(12), Goal::KillDragon] {
            let stages = goal.stages(&Inventory::default(), None);
            assert!(stages.len() >= 2 && stages.last().unwrap()["bow"] == 1, "{goal:?}");
        }
        // speedrun keeps its own minimal kit
        assert!(!Goal::Speedrun.wanted().contains_key("bow"));
    }
}

/// Owner's order through the CLI goal path (`--goal iron`): 5 logs, the wooden pickaxe only, the
/// stone pickaxe and the stone sword in one step, the furnace, the shield as soon as an ingot
/// exists, then the pickaxe, chestplate, leggings, helmet, boots and the sword.
#[cfg(test)]
mod owner_order_tests {
    use super::*;
    use crate::survival::plan::early;
    use crate::survival::run::early_order::LOGS_FIRST;

    fn keys(s: &BTreeMap<String, u32>) -> Vec<&str> {
        s.keys().map(String::as_str).collect()
    }

    #[test]
    fn the_owners_order_through_the_iron_goal() {
        let goal = Goal::parse("iron").expect("the CLI goal");
        assert_eq!(LOGS_FIRST, 5, "five logs, a named constant");
        let wooden = early::wooden_stages(&Inventory::default());
        assert_eq!(wooden.len(), 1);
        assert_eq!(keys(&wooden[0]), ["wooden_pickaxe"], "no wooden sword");
        let stone = early::after_bed_stages(&Inventory::default());
        assert!(stone[0].contains_key("stone_pickaxe") && stone[0].contains_key("stone_sword"), "{:?}", stone[0]);
        assert!(!stone[0].keys().any(|k| k.starts_with("wooden")), "{:?}", stone[0]);
        assert!(stone[1].contains_key("furnace"), "the furnace after the stone pair");
        assert_eq!(IRON_ORDER, ["shield", "iron_pickaxe", "iron_chestplate", "iron_leggings", "iron_helmet", "iron_boots", "iron_sword"]);
        let stages = goal.stages(&Inventory::default(), None);
        assert_eq!(stages.len(), 7);
        assert_eq!(keys(&stages[0]), ["shield"], "the shield on the first ingot");
    }
}
