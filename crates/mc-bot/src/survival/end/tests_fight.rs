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
        sim.cloud_at = Vec3::new(0.5, 64.0, 4.0);
        assert_eq!(drive_with(&mut sim, Exit::Stay, MAX_TICKS, bed), Outcome::Done);
        sim
    };
    let (plain, bed) = (go(false), go(true));
    assert_eq!((bed.deaths, bed.void_deaths), (0, 0));
    assert!(bed.strikes >= 3, "strikes {}", bed.strikes);
    assert!(bed.tick < plain.tick, "bed {} vs sword and bow {}", bed.tick, plain.tick);
}

#[test]
fn the_bed_strike_gives_way_below_14_health_or_without_beds() {
    use super::bedstrike::BedStrike;
    let mut sim = Sim::new();
    sim.crystals.clear();
    sim.tick = 1100;
    sim.beds = 0;
    let mut strike = BedStrike::default();
    assert!(sim.observe_with(|o| strike.step(o, 0)).is_none() && strike.finished());
    let mut hurt = BedStrike::default();
    sim.health = 13.0;
    assert!(sim.observe_with(|o| hurt.step(o, 8)).is_none() && hurt.finished());
}
