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
fn zz_trace() {
    let mut sim = Sim::new();
    let mut fight = Fight::new(Exit::Stay);
    let mut log = String::new();
    for t in 0..6100 {
        let charged = sim.swing_cooldown == 0;
        let act: EndAct = sim.observe_with(|o| fight.step(o, charged));
        if ((5700..5705).contains(&t) || t == 6000 || t == 6050) && sim.crystals.len() <= 2 {
            use crate::survival::combat::grid::Grid;
            let bars: Vec<(i32, i32)> = (-45..=-43).flat_map(|x| (78..=83).map(move |y| (x, y))).filter(|&(x, y)| sim.grid.kind(crate::world::BlockPos::new(x, y, -1)).is_solid()).collect();
            log += &format!("bars {bars:?}
");
            log += &format!("arrows {} {t}: {:?} feet {:.1},{:.1},{:.1} blocks {} cr {:?}\n", sim.arrows, act, sim.feet.x, sim.feet.y, sim.feet.z, sim.blocks, sim.crystals.iter().map(|c| c.id).collect::<Vec<_>>());
        }
        sim.apply(&act);
        sim.advance();
    }
    panic!("{log}");
}
