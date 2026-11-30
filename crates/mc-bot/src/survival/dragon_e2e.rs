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
    if y >= 100 || y < 0 {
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
    if let Some(b) = stronghold(p) {
        return b;
    }
    if (20..23).contains(&x) && (-10..-7).contains(&z) && (62..=63).contains(&y) {
        return "water";
    }
    if (30..34).contains(&x) && (30..34).contains(&z) && (62..=63).contains(&y) {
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
        if x.rem_euclid(11) == 5 && z.rem_euclid(11) == 5 {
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
    let herd = [("cow", 4, 4), ("cow", -6, 8), ("cow", 7, 12), ("cow", -9, 3), ("cow", 12, -8), ("cow", -3, 14), ("pig", 8, -6), ("pig", -10, -4), ("pig", 5, 8),
        ("sheep", -4, -9), ("sheep", 3, -7), ("chicken", 2, 10), ("chicken", -2, 11), ("chicken", 6, 6)];
    for (i, (s, x, z)) in herd.iter().enumerate() {
        m.animals.push(MockAnimal::new(i as i32 + 1, s, (*x, 64, *z)));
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

/// Known bug (reported, in `run/endermen_live.rs`): the speedrun kit has no armor but the
/// pearl hunt refuses a body under 10 armor points. This documents what happens today.
#[test]
fn speedrun_kit_cannot_hunt_endermen_without_armor() {
    let _bound = crate::watchdog::watchdog(80);
    let mut run = new_run();
    let out = survive_until(&mut run, &Goal::Speedrun);
    assert!(matches!(&out, Outcome::Stuck(w) if w.contains("ender pearls")), "{out:?}");
    // everything before it worked: the portal was lit and used, and the rods are in the pack
    assert_eq!(run.body.dim, Dim::Nether);
    assert_eq!(Body::count(&run.body, "blaze_rod"), 7);
}

#[test]
fn speedrun_from_nothing() {
    let _bound = crate::watchdog::watchdog(80);
    let mut run = new_run();
    run.body.m.armor = 13;
    let out = survive_until(&mut run, &Goal::Speedrun);
    eprintln!("outcome: {out:?}
trips: {:?}
feet {:?} dug {} throws {} frames {}
inv: {:?}", run.body.trips, run.body.m.feet, run.body.strong.dug, run.body.strong.throws, run.body.strong.frames.len(), run.body.m.inv);
    assert_eq!(out, Outcome::Done);
}

#[test]
fn kill_dragon_from_nothing() {
    let _bound = crate::watchdog::watchdog(80);
    let mut run = new_run();
    let out = survive_until(&mut run, &Goal::KillDragon);
    eprintln!("outcome: {out:?}\ntrips: {:?}\nfeet {:?} dug {} throws {} frames {}\ninv: {:?}", run.body.trips, run.body.m.feet, run.body.strong.dug, run.body.strong.throws, run.body.strong.frames.len(), run.body.m.inv);
    assert_eq!(out, Outcome::Done);
}
