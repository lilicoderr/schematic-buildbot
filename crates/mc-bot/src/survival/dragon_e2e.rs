//! End-to-end mock of the whole dragon run: a scripted world per dimension and one body that
//! carries inventory across them. `survive_until(KillDragon | Speedrun)` runs from nothing
//! through every stage hook; each assertion names the stage it belongs to.

use crate::survival::goal::{survive_until, Goal};
use crate::survival::run::mock::{Mock, MockAnimal};
use crate::survival::run::{Body, Outcome, Run, State};
use crate::survival::nether::dimension::Dim;
use crate::world::BlockPos;

fn tree(p: BlockPos) -> Option<&'static str> {
    // a trunk every 11 by 13 blocks
    let (dx, dz) = ((p.x + 5).rem_euclid(11) - 5, (p.z + 3).rem_euclid(13) - 3);
    if dx == 0 && dz == 0 && (64..68).contains(&p.y) {
        return Some("oak_log");
    }
    (dx.abs() <= 1 && dz.abs() <= 1 && (68..70).contains(&p.y)).then_some("oak_leaves")
}

/// Pools, ponds and ruins repeat every this many blocks (a real world has them everywhere).
pub const PERIOD: i32 = 96;
pub const RUIN: (i32, i32) = (50, 66);

/// Where the stronghold is (the seed gives this spot to the bot; its eyes dive over it).
pub const STRONGHOLD: (i32, i32) = (1500, 800);
/// The portal room: a 5 by 5 ring of frames around a 3 by 3 pit, centred here, at floor level.
pub const ROOM: (i32, i32) = (1560, 800);
pub const FLOOR: i32 = 40;
/// The wall the staircase dug from the dive spot meets (x 1526, thin, tall enough for the
/// diagonal to cross it between y 39 and 47); behind it a great hall (floor 39, 7 high).
const WALL_X: i32 = 1526;

fn stronghold(p: BlockPos) -> Option<&'static str> {
    let (x, y, z) = (p.x, p.y, p.z);
    if !(STRONGHOLD.1 - 21..=STRONGHOLD.1 + 21).contains(&z) || !(FLOOR - 1..=FLOOR + 7).contains(&y) || !(WALL_X..=1579).contains(&x) {
        return None;
    }
    let edge = x == WALL_X || x == 1579 || z == STRONGHOLD.1 - 21 || z == STRONGHOLD.1 + 21 || y == FLOOR - 1 || y == FLOOR + 7;
    if edge {
        return Some("stone_bricks");
    }
    let (dx, dz) = (x - ROOM.0, z - ROOM.1);
    let ring = dx.abs().max(dz.abs()) == 2 && dx.abs().min(dz.abs()) < 2;
    if y == FLOOR && ring {
        return Some("end_portal_frame");
    }
    Some("air")
}

/// The Nether: netherrack to y 63 and a ceiling at 100, a fortress platform (bricks, a spawner)
/// around (70, 40), a warped forest with a hillside to its west.
pub fn nether_world(p: BlockPos) -> &'static str {
    let (x, y, z) = (p.x, p.y, p.z);
    if !(0..100).contains(&y) {
        return "bedrock";
    }
    let fort = (55..=85).contains(&x) && (25..=55).contains(&z);
    if fort && y == 63 {
        return "nether_bricks";
    }
    if fort && (64..=67).contains(&y) {
        let rim = x == 55 || x == 85 || z == 25 || z == 55;
        if (x, y, z) == (70, 64, 40) {
            return "spawner";
        }
        if rim && (x + z) % 3 != 0 {
            return "nether_bricks";
        }
        return "air";
    }
    let warped = (10..=48).contains(&x) && (25..=60).contains(&z);
    if warped && y == 63 {
        return "warped_nylium";
    }
    if warped && (64..=68).contains(&y) && (x - 10) % 9 == 0 && (z - 25) % 9 == 0 {
        return "warped_stem";
    }
    // a hillside to dig a cover into, west of the forest
    if (-6..=9).contains(&x) && (25..=60).contains(&z) && (64..=70).contains(&y) {
        return "netherrack";
    }
    if y <= 63 {
        return "netherrack";
    }
    "air"
}

/// The End as the mock body sees it (the fight itself runs on `Sim`): void and the obsidian platform.
pub fn end_world(p: BlockPos) -> &'static str {
    if p.y == 48 && (98..=102).contains(&p.x) && (-2..=2).contains(&p.z) { "obsidian" } else { "air" }
}

/// Overworld: grass at 63, trees, a gravel patch, a pond, a lava pool, coal, iron and diamonds.
pub fn overworld(p: BlockPos) -> &'static str {
    if let Some(t) = tree(p) {
        return t;
    }
    let (x, y, z) = (p.x, p.y, p.z);
    // a ruined portal: a wall of obsidian, 4 wide and 3 high, far from the lava
    let (px, pz) = (x.rem_euclid(PERIOD), z.rem_euclid(PERIOD));
    if (RUIN.0..RUIN.0 + 4).contains(&px) && pz == RUIN.1 && (63..=65).contains(&y) {
        return "obsidian";
    }
    if let Some(b) = stronghold(p) {
        return b;
    }
    if (20..23).contains(&px) && (86..89).contains(&pz) && (62..=63).contains(&y) {
        return "water";
    }
    if (30..34).contains(&px) && (30..34).contains(&pz) && y == 63 {
        return "lava";
    }
    if x.rem_euclid(9) == 4 && z.rem_euclid(9) == 4 && y == 63 {
        return "gravel";
    }
    // exposed outcrops on the surface (the mock has no caves): iron, coal and diamonds
    if y == 63 {
        if x.rem_euclid(7) == 3 && z.rem_euclid(7) == 3 {
            return "iron_ore";
        }
        if x.rem_euclid(6) == 1 && z.rem_euclid(6) == 1 {
            return "coal_ore";
        }
        if x.rem_euclid(5) == 2 && z.rem_euclid(5) == 2 {
            return "diamond_ore";
        }
    }
    match y {
        y if y >= 64 => "air",
        63 => "grass_block",
        60..=62 => "dirt",
        y if y < -5 => "bedrock",
        _ => "stone",
    }
}

pub fn overworld_mock() -> Mock {
    let mut m = Mock::new(overworld);
    m.meals = 20;
    // a big herd on the meadow: 120 animals scattered over 100 by 100 blocks; a third are
    // chickens, since the 64 arrows take 16 feathers and the mock herd never breeds
    let kinds = ["cow", "cow", "pig", "sheep", "chicken", "chicken"];
    for i in 0..120i32 {
        let (x, z) = ((i * 37 + 11) % 100 - 50, (i * 53 + 7) % 100 - 50);
        m.animals.push(MockAnimal::new(i + 1, kinds[i as usize % kinds.len()], (x, 64, z)));
    }
    m
}

fn new_run() -> Run<super::dragon_e2e_body::E2e> {
    let mut run = Run::new(super::dragon_e2e_body::E2e::new(overworld_mock()), State::default());
    run.log = Box::new(|l| if !l.starts_with("LOOK") && !l.starts_with("looking") && !l.starts_with("status") { eprintln!("  {l}") });
    run.deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
    // the seed: a fortress in Nether coordinates, the stronghold in Overworld ones
    run.fortresses = vec![(70, 40)];
    run.strongholds = vec![STRONGHOLD];
    run
}

/// [`new_run`] at morning (tick 1000): the bow's string comes from spiders, which only come out
/// at night, so the stage has to wait for dusk the way the live bot does.
fn dragon_run() -> Run<super::dragon_e2e_body::E2e> {
    let mut run = new_run();
    run.body.m.time = Some(1000);
    run.body.m.spawn_spiders = true;
    run
}

/// What every full run must leave behind, stage by stage.
fn assert_full_run(run: &Run<super::dragon_e2e_body::E2e>, out: &Outcome) {
    let b = &run.body;
    assert_eq!(*out, Outcome::Done, "no stage may stop, hang or say NotImplemented");
    // stage 2: the portal was lit at a place the bot remembers
    let p = b.saved[&Dim::Overworld].changed.iter().filter(|e| *e.1 == "nether_portal").map(|e| *e.0).min_by_key(|p| (p.y, p.x, p.z)).expect("a lit portal");
    let ow_portal = (p.x, p.y, p.z);
    // dimension switches: Overworld -> Nether -> Overworld -> End, nothing else
    let dims: Vec<(Dim, Dim)> = b.trips.iter().map(|t| (t.0, t.1)).collect();
    assert_eq!(dims, vec![(Dim::Overworld, Dim::Nether), (Dim::Nether, Dim::Overworld), (Dim::Overworld, Dim::End)]);
    // coordinates: the Nether side is at x/8, z/8 of the portal (searched 16 around), and the way
    // back lands at the same Overworld portal
    let nether = b.trips[0].2;
    assert!((nether.0 - ow_portal.0.div_euclid(8)).abs() <= 16 && (nether.2 - ow_portal.2.div_euclid(8)).abs() <= 16, "{nether:?} vs {ow_portal:?}");
    let back = b.trips[1].2;
    assert!((back.0 - ow_portal.0).abs() <= 8 && (back.2 - ow_portal.2).abs() <= 8, "{back:?} vs {ow_portal:?}");
    // stage 3: rods and pearls were fetched in the Nether and spent on eyes
    assert!(b.kills >= 12, "pearls from endermen: {}", b.kills);
    assert!(b.spawned >= 1, "the spawner was camped");
    // stage 4: twelve eyes sit in the frames and the portal is open in the Overworld
    assert_eq!(b.strong.frames.values().filter(|e| **e).count(), 12);
    let portal = b.saved[&Dim::Overworld].changed.values().filter(|n| **n == "end_portal").count();
    assert_eq!(portal, 9);
    // stages 5-6: in the End, the dragon dead
    assert_eq!(b.dim, Dim::End);
    assert!(b.sim.dragon_dead, "the dragon lives");
}

#[test]
fn speedrun_from_nothing() {
    let _bound = crate::watchdog::watchdog(80);
    let mut run = new_run();
    // no armor in the speedrun kit: the pearl hunt fights from cover with a sword and food
    assert_eq!(run.body.armor_worn(), 0);
    let out = survive_until(&mut run, &Goal::Speedrun);
    assert_full_run(&run, &out);
    // the kit of the speedrun: no diamonds
    assert!(!run.body.m.inv.tools.iter().any(|t| t.0.starts_with("diamond")));
}

#[test]
fn kill_dragon_from_nothing() {
    let _bound = crate::watchdog::watchdog(80);
    let mut run = dragon_run();
    let out = survive_until(&mut run, &Goal::KillDragon);
    assert_full_run(&run, &out);
    // the iron set, the bow and the portal kit (flint and steel) were made; diamond is an upgrade
    // and no diamond was mined for the run
    for item in ["iron_sword", "bow", "flint_and_steel"] {
        assert!(Body::count(&run.body, item) >= 1, "{item}");
    }
    assert!(!run.body.m.inv.tools.iter().any(|t| t.0.starts_with("diamond")));
}

/// The per-stage live tests start a stage in its dimension and do not want the chain: a body that
/// does not know its dimension (the live one today) must still run the End fight directly.
#[test]
fn a_body_without_a_dimension_runs_only_the_hook_it_is_asked() {
    use crate::survival::dragon;
    let mut run = Run::new(overworld_mock(), State::default());
    assert!(matches!(dragon::run_stage(&mut run, &Goal::KillDragon), Outcome::NotImplemented(_)));
}

/// A ruined portal's bottom row lies at floor level, with no free face until the row above is
/// gone: the stage must mine what it can reach first (it used to stop at the first block it could not).
#[test]
fn a_buried_row_of_obsidian_does_not_stop_the_portal_stage() {
    use crate::survival::nether::body::NetherBody;
    let mut e = super::dragon_e2e_body::E2e::new(overworld_mock());
    e.m.inv.tools.push(("diamond_pickaxe".into(), 1000));
    e.m.inv.items.insert("flint_and_steel".into(), 1);
    e.m.inv.items.insert("cobblestone".into(), 64);
    e.m.feet = (45, 64, 72);
    let r = crate::survival::nether::obsidian_run::ready(&mut e);
    if r.is_err() {
        for t in NetherBody::find(&e, &["obsidian"], 20) {
            eprintln!("left {t:?}: mine_safe {} safe_obs {} spot {:?}", crate::survival::nether::obsidian::mine_safe(&e, t), crate::survival::nether::hazard::safe_obsidian(&e, t), crate::survival::nether::run::dig_spot(&e, t).map(|p| p.len()));
        }
        eprintln!("feet {:?}", e.m.feet);
    }
    r.expect("the portal stands");
    assert!(NetherBody::find(&e, &["nether_portal"], 1).len() == 1);
}

/// Dying once in the End: the run walks back to the stronghold portal and finishes the fight.
#[test]
fn a_death_in_the_end_is_answered_by_one_re_entry() {
    let _bound = crate::watchdog::watchdog(80);
    let mut run = dragon_run();
    run.body.die_in_end = 1;
    let out = survive_until(&mut run, &Goal::KillDragon);
    assert_full_run_but_trips(&run, &out);
    let dims: Vec<(Dim, Dim)> = run.body.trips.iter().map(|t| (t.0, t.1)).collect();
    let tail = &dims[dims.len() - 3..];
    assert_eq!(tail, [(Dim::Overworld, Dim::End), (Dim::End, Dim::Overworld), (Dim::Overworld, Dim::End)]);
    assert!(run.end_portal.is_some());
}

/// A bot that keeps dying gives up after two re-entries and says so.
#[test]
fn deaths_in_the_end_are_capped() {
    let _bound = crate::watchdog::watchdog(80);
    let mut run = dragon_run();
    run.body.die_in_end = 3;
    let out = survive_until(&mut run, &Goal::KillDragon);
    match out {
        Outcome::Stuck(m) => assert!(m.contains("gave up after 2 re-entries"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(run.body.trips.iter().filter(|t| t.1 == Dim::End).count(), 3);
}

/// The CLI's `--goal kill-dragon` (through `Goal::parse`, as `survival_run_cmd` does) from a bag
/// that meets every gear stage, standing in the End: the fight must run, not a Done from the
/// stage loop.
#[test]
fn kill_dragon_goal_in_the_end_with_the_kit_runs_the_fight() {
    let _bound = crate::watchdog::watchdog(80);
    let goal = Goal::parse("kill-dragon").expect("the CLI's goal name");
    let mut run = new_run();
    for item in crate::survival::goal::IRON_SET {
        run.body.m.inv.add(item, 1, None);
    }
    run.body.m.inv.add("bow", 1, None);
    run.body.m.inv.add("arrow", crate::survival::goal::BOW_ARROWS, None);
    run.body.m.inv.add("cooked_beef", 32, None);
    // the reserve of the goal too: blocks, torches and food (as the live bag held them)
    run.body.m.inv.add("cobblestone", 192, None);
    run.body.m.inv.add("torch", 16, None);
    run.body.m.inv.add("oak_planks", 64, None);
    run.body.switch(Dim::End, (100, 49, 0));
    let out = survive_until(&mut run, &goal);
    assert_eq!(out, Outcome::Done);
    assert!(run.body.sim.dragon_dead, "the dragon lives: the fight did not run");
}

fn assert_full_run_but_trips(run: &Run<super::dragon_e2e_body::E2e>, out: &Outcome) {
    assert_eq!(*out, Outcome::Done);
    assert_eq!(run.body.dim, Dim::End);
    assert!(run.body.sim.dragon_dead, "the dragon lives");
}
