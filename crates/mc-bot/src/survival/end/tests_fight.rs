//! End to end on the simulator: crystals (open and caged) and the dragon, with no void death.

use super::fight::{Exit, Fight};
use super::sim_end::Sim;
use super::EndAct;
use crate::world::Vec3;

const MINUTE: i32 = 1200;

/// Run the fight; returns the tick the loop stopped at.
fn run(sim: &mut Sim, fight: &mut Fight, max: i32, stop: impl Fn(&Sim) -> bool) -> i32 {
    for _ in 0..max {
        if stop(sim) {
            break;
        }
        let charged = sim.swing_cooldown == 0;
        let act: EndAct = sim.observe_with(|o| fight.step(o, charged));
        sim.apply(&act);
        sim.advance();
    }
    sim.tick
}

#[test]
fn every_open_crystal_falls_to_the_bow() {
    let mut sim = Sim::new();
    let mut fight = Fight::new(Exit::Stay);
    run(&mut sim, &mut fight, 12 * MINUTE, |s| s.crystals.iter().all(|c| c.caged));
    let open = sim.crystals.iter().filter(|c| !c.caged).count();
    assert_eq!(open, 0, "open crystals left; tick {}", sim.tick);
    assert_eq!(sim.void_deaths, 0);
}

#[test]
fn without_a_bow_the_fight_stops_at_once_with_a_message() {
    use crate::survival::run::Outcome;
    let mut sim = Sim::new();
    sim.bow = false;
    let out = super::driver::drive_with(&mut sim, Exit::Stay, 2000, false);
    assert_eq!(out, Outcome::Stuck(super::fight::NO_ARROWS.into()));
    assert_eq!(sim.tick, 0, "nothing was done before the stop");
    // no arrow left is the same stop, and a bow with arrows is not
    assert!(super::fight::no_ammo(&sim.crystals, true, 0));
    assert!(!super::fight::no_ammo(&sim.crystals, true, 1));
    assert!(!super::fight::no_ammo(&[], false, 0));
}

#[test]
fn the_caged_crystals_fall_to_towers_and_a_hole_without_the_void() {
    let mut sim = Sim::new();
    let mut fight = Fight::new(Exit::Stay);
    run(&mut sim, &mut fight, 25 * MINUTE, |s| s.crystals.is_empty());
    assert!(sim.crystals.is_empty(), "left: {:?}; tick {}", sim.crystals.iter().map(|c| c.id).collect::<Vec<_>>(), sim.tick);
    assert_eq!(sim.void_deaths, 0);
}

#[test]
fn endermen_are_never_stared_at() {
    let mut sim = Sim::new();
    sim.enders = vec![Vec3::new(10.5, 64.0, 20.5), Vec3::new(-15.5, 64.0, 25.5), Vec3::new(30.5, 64.0, -5.5)];
    let mut fight = Fight::new(Exit::Stay);
    run(&mut sim, &mut fight, 25 * MINUTE, |s| s.crystals.is_empty());
    assert_eq!(sim.angered, 0);
}

#[test]
fn the_dragon_dies_to_sword_and_bow_without_a_void_death() {
    let mut sim = Sim::new();
    let mut fight = Fight::new(Exit::Stay);
    let end = run(&mut sim, &mut fight, 60 * MINUTE, |s| s.dragon_dead);
    assert!(sim.dragon_dead, "dragon hp {} at tick {end}", sim.dragon_hp);
    assert_eq!(sim.void_deaths, 0);
    assert!(end < 45 * MINUTE, "too slow: {end}");
    assert_eq!(sim.deaths, 0, "deaths");
}

#[test]
fn the_driver_runs_the_fight_to_a_dead_dragon() {
    use super::driver::{drive, MAX_TICKS};
    use crate::survival::run::Outcome;
    let mut sim = Sim::new();
    assert_eq!(drive(&mut sim, Exit::Stay, MAX_TICKS), Outcome::Done);
    assert_eq!(sim.void_deaths, 0);
}

#[test]
fn after_the_kill_the_bot_walks_into_the_exit_portal_without_a_void_death() {
    let mut sim = Sim::new();
    let mut fight = Fight::new(Exit::Portal);
    let end = run(&mut sim, &mut fight, 60 * MINUTE, |s| s.exited);
    assert!(sim.dragon_dead && sim.exited, "tick {end}, dragon hp {}", sim.dragon_hp);
    assert_eq!((sim.void_deaths, sim.deaths), (0, 0));
    assert!(sim.feet.y >= 60.0);
}

#[test]
fn the_driver_leaves_through_the_portal() {
    use super::driver::{drive, MAX_TICKS};
    use crate::survival::run::Outcome;
    let mut sim = Sim::new();
    assert_eq!(drive(&mut sim, Exit::Portal, MAX_TICKS), Outcome::Done);
    assert!(sim.exited);
}

#[test]
fn a_knock_over_the_island_edge_is_clutched_and_costs_no_void_death() {
    let mut sim = Sim::new();
    let mut fight = Fight::new(Exit::Stay);
    sim.feet = Vec3::new(76.5, 64.6, 0.5);
    sim.on_ground = false;
    sim.vel_y = 0.2;
    run(&mut sim, &mut fight, 400, |_| false);
    assert_eq!(sim.void_deaths, 0);
    assert_eq!(sim.deaths, 0);
    assert!(sim.feet.y > 60.0, "{:?}", sim.feet);
}

#[test]
fn the_bed_strike_kills_faster_than_sword_and_bow_with_no_death() {
    use super::driver::{drive_with, MAX_TICKS};
    use crate::survival::run::Outcome;
    let go = |bed: bool| {
        let mut sim = Sim::new();
        sim.beds = if bed { 8 } else { 0 };
        sim.armor = (20.0, 8.0);
        sim.cloud_at = Vec3::new(0.5, 64.0, 4.0);
        assert_eq!(drive_with(&mut sim, Exit::Stay, MAX_TICKS, bed), Outcome::Done);
        sim
    };
    let (plain, bed) = (go(false), go(true));
    assert_eq!((bed.deaths, bed.void_deaths), (0, 0));
    // the crystals die only near the end of a perch window, so this run gets what is left of it
    assert!(bed.strikes >= 2, "strikes {}", bed.strikes);
    assert!(bed.tick < plain.tick, "bed {} vs sword and bow {}", bed.tick, plain.tick);
}

/// Why a full run showed only 1-2 strikes: the last crystal fell about 10 ticks before the perch
/// ended (strikes wait for the crystals), so the bot had no time for more. With the crystals
/// gone and a whole perch ahead it strikes at the pace health allows.
#[test]
fn a_whole_perch_gives_three_strikes_in_diamond() {
    let mut sim = Sim::new();
    sim.crystals.clear();
    sim.beds = 8;
    sim.armor = (20.0, 8.0);
    sim.cloud_at = Vec3::new(0.5, 64.0, 4.0);
    sim.tick = 1000;
    let mut fight = Fight::new(Exit::Stay);
    let mut bed = super::bedstrike::BedStrike::default();
    for _ in 0..360 {
        let act = sim.observe_with(|o| bed.step(o, sim.beds, sim.armor).unwrap_or_else(|| fight.step(o, true)));
        sim.apply(&act);
        sim.advance();
    }
    assert_eq!((sim.deaths, sim.void_deaths), (0, 0));
    assert!(sim.strikes >= 3, "strikes {}", sim.strikes);
}

#[test]
fn the_bed_strike_gives_way_below_14_health_or_without_beds() {
    use super::bedstrike::BedStrike;
    let mut sim = Sim::new();
    sim.crystals.clear();
    sim.tick = 1100;
    sim.beds = 0;
    let mut strike = BedStrike::default();
    assert!(sim.observe_with(|o| strike.step(o, 0, (0.0, 0.0))).is_none() && strike.finished());
    let mut hurt = BedStrike::default();
    sim.health = 13.0;
    assert!(sim.observe_with(|o| hurt.step(o, 8, (0.0, 0.0))).is_none());
}

mod blast {
    use super::super::bedstrike::{blast_damage, STAND};
    use crate::survival::combat::grid::{Kind, TestGrid};
    use crate::world::Vec3;

    /// The bed at (0, 64, 8), the bot STAND blocks behind it, a one-high wall against the bot.
    fn world(wall: bool) -> (TestGrid, Vec3, Vec3) {
        let mut g = TestGrid::flat(64);
        if wall {
            g.fill((-1, 64, 8 + STAND - 1), (1, 64, 8 + STAND - 1), Kind::Solid);
        }
        (g, Vec3::new(0.5, 64.5, 8.5), Vec3::new(0.5, 64.0, 8.5 + f64::from(STAND)))
    }

    #[test]
    fn without_a_wall_the_blast_kills_an_unarmoured_bot() {
        let (g, c, feet) = world(false);
        assert!(blast_damage(&g, c, feet, (0.0, 0.0)) > 20.0);
    }

    #[test]
    fn behind_the_wall_a_bot_at_14_health_survives_in_iron_and_diamond() {
        let (g, c, feet) = world(true);
        let bare = blast_damage(&g, c, feet, (0.0, 0.0));
        let iron = blast_damage(&g, c, feet, (15.0, 0.0));
        let diamond = blast_damage(&g, c, feet, (20.0, 8.0));
        assert!(diamond < iron && iron < bare, "{diamond} {iron} {bare}");
        assert!(14.0 - iron >= 6.0 && 14.0 - diamond >= 6.0, "iron {iron} diamond {diamond}");
    }
}

mod crossing {
    use super::*;
    use crate::survival::combat::grid::Kind;
    use crate::survival::end::sim_end::GROUND;
    use crate::world::BlockPos;

    /// The bot on a 5x5 spawn platform 100 blocks east of the fountain, a void gap to the island.
    fn platform() -> Sim {
        let mut sim = Sim::new();
        for x in 98..=102 {
            for z in -2..=2 {
                sim.grid.edits.insert(BlockPos::new(x, GROUND - 1, z), Kind::Solid);
            }
        }
        sim.feet = Vec3::new(100.5, f64::from(GROUND), 0.5);
        sim.crystals.clear();
        sim
    }

    #[test]
    fn the_bot_walks_to_the_platform_edge_and_bridges_to_the_island() {
        let mut sim = platform();
        let mut fight = Fight::new(Exit::Stay).approaching(Vec3::new(0.5, 64.0, 0.5));
        run(&mut sim, &mut fight, 400, |s| s.feet.x < 75.0);
        assert!(sim.feet.x < 75.0, "{:?} blocks {} log {:?}", sim.feet, sim.blocks, sim.bridge_log);
        assert_eq!(sim.void_deaths, 0);
        assert!(sim.blocks < 128 && sim.blocks > 90, "blocks {}", sim.blocks);
        assert!(super::super::route::ground_reach(&sim.grid, sim.feet, Vec3::new(0.5, 64.0, 0.5)));
    }

    #[test]
    fn a_gap_without_blocks_is_not_attempted() {
        let mut sim = platform();
        sim.blocks = 10;
        let mut fight = Fight::new(Exit::Stay).approaching(Vec3::new(0.5, 64.0, 0.5));
        run(&mut sim, &mut fight, 200, |_| false);
        assert!(sim.feet.x > 97.0 && sim.void_deaths == 0, "{:?}", sim.feet);
    }

    /// Live: the bridge deck at y 48 ends beside a solid mass (x 41..48) whose top is 8 blocks up.
    /// No ground walk reaches the island; the bot must climb the mass (a stair dug into it, or a
    /// pillar) and then reach the island centre. No void death, no stall at the bridge end.
    fn wall_island() -> (Sim, Vec3) {
        let mut sim = Sim::blank();
        for x in 0..=6 {
            for z in -2..=2 {
                sim.grid.edits.insert(BlockPos::new(x, 47, z), Kind::Solid);
            }
        }
        for x in 41..=48 {
            for z in -2..=2 {
                for y in 40..=55 {
                    sim.grid.edits.insert(BlockPos::new(x, y, z), Kind::Solid);
                }
            }
        }
        sim.feet = Vec3::new(0.5, 48.0, 0.5);
        (sim, Vec3::new(45.5, 48.0, 0.5))
    }

    /// Live: a bot stood still on a one-block bridge inside a breath cloud (no spot with the edge
    /// margin in reach, so no way out by ring search). It must step away from the cloud.
    #[test]
    fn in_breath_on_a_one_block_bridge_the_bot_steps_away() {
        let mut sim = Sim::blank();
        for x in 0..=30 {
            sim.grid.edits.insert(BlockPos::new(x, 47, 0), Kind::Solid);
        }
        sim.feet = Vec3::new(15.5, 48.0, 0.5);
        sim.clouds.push((super::super::Cloud { pos: Vec3::new(14.5, 48.0, 0.5), radius: 3.0 }, 600));
        let mut fight = Fight::new(Exit::Stay);
        let act: EndAct = sim.observe_with(|o| fight.step(o, false));
        match act {
            EndAct::Walk { to } => assert!(to.x > 15.5 && to.z == 0.5, "walks {to:?}"),
            other => panic!("expected a step away from the cloud, got {other:?}"),
        }
    }

    #[test]
    fn stalled_at_the_wall_the_bot_pillars_up_and_walks_on() {
        let (mut sim, goal) = wall_island();
        sim.feet = Vec3::new(40.5, 48.0, 0.5);
        sim.blocks = 20;
        let mut fight = Fight::new(Exit::Stay).approaching(goal);
        run(&mut sim, &mut fight, 600, |s| s.on_ground && s.feet.y >= 55.5 && super::super::route::ground_reach(&s.grid, s.feet, goal));
        assert!(super::super::route::ground_reach(&sim.grid, sim.feet, goal), "{:?} blocks {}", sim.feet, sim.blocks);
        assert!(sim.feet.y >= 55.5, "{:?}", sim.feet);
        assert_eq!(sim.void_deaths, 0);
    }

    #[test]
    fn the_bot_climbs_the_island_wall_from_the_bridge_end() {
        let (mut sim, goal) = wall_island();
        let mut fight = Fight::new(Exit::Stay).approaching(goal);
        run(&mut sim, &mut fight, 2400, |s| s.on_ground && super::super::route::ground_reach(&s.grid, s.feet, goal));
        assert!(super::super::route::ground_reach(&sim.grid, sim.feet, goal), "not on the island: {:?} log {:?}", sim.feet, sim.bridge_log);
        assert!(sim.feet.y >= 55.5, "{:?}", sim.feet);
        assert_eq!(sim.void_deaths, 0);
    }
}
