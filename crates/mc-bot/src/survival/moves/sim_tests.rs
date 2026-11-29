use super::bridge::*;
const Y: i32 = 64;
use super::sim::*;

fn bridge(mode: Mode, n: i32) -> (Sim, Bridge, u32) {
    let mut sim = Sim::void(n + 5);
    let mut b = Bridge::new(Opts { mode, ..Opts::default() }, (1, 0), false, n, sim.blocks).unwrap();
    let t = sim.run(&mut b, 2000);
    (sim, b, t)
}

#[test]
fn thirty_blocks_over_void_safe_without_a_fall() {
    let (sim, b, t) = bridge(Mode::Safe, 30);
    assert!(!sim.fell && b.stop() == Stop::Done && sim.placed >= 28, "{} {} {t}", sim.fell, sim.placed);
    println!("safe {:.2} blocks/s", blocks_per_second(30, t));
}

#[test]
fn thirty_blocks_over_void_speed_is_much_faster() {
    let (s1, _, ts) = bridge(Mode::Safe, 30);
    let (s2, b, tf) = bridge(Mode::Speed, 30);
    assert!(!s1.fell && !s2.fell && b.stop() == Stop::Done && !b.fell_back);
    println!("speed {:.2} blocks/s", blocks_per_second(30, tf));
    assert!(f64::from(ts) >= 1.5 * f64::from(tf), "safe {ts} speed {tf}");
}

#[test]
fn max_mode_runs_near_sprint_speed() {
    let (sim, b, t) = bridge(Mode::Max, 60);
    let bps = blocks_per_second(60, t);
    println!("max {bps:.2} blocks/s");
    assert!(!sim.fell && b.stop() == Stop::Done && !b.fell_back);
    assert!(bps >= 5.0, "{bps}");
}

use super::clutch::{can_save_with_water, Dim, Kit};
use super::knock::Recovery;
use crate::survival::combat::grid::{Grid, Kind};
use crate::world::{BlockPos, Vec3};

fn drop(h: f64, dim: Dim, kit: Kit) -> Sim {
    let mut s = Sim::ground(h);
    let mut rec = Recovery { fell_from: f64::from(Y) + h, level: Y - 1, ..Recovery::default() };
    for _ in 0..300 {
        match rec.step(&s.grid, &s.rig, dim, kit) {
            Some((act, c)) => {
                s.clutch(c, dim);
                s.apply(&act);
            }
            None => break,
        }
    }
    s
}

#[test]
fn water_clutch_from_20_40_60_blocks_takes_no_damage_when_the_window_is_hit() {
    let kit = Kit { blocks: 0, water: true, soft: false };
    for h in [20.0, 40.0, 60.0] {
        let (mut saved, mut total) = (0, 0);
        for k in 0..8 {
            let h = h + f64::from(k) * 0.5;
            let probe = Sim::ground(h);
            let reachable = can_save_with_water(&probe.grid, &probe.rig);
            let s = drop(h, Dim::Overworld, kit);
            total += 1;
            if reachable {
                saved += 1;
                assert!(s.damage < 1e-9 && s.water_used == 1, "h={h} damage={} water={}", s.damage, s.water_used);
                assert_eq!(s.grid.kind(BlockPos::new(0, Y, 0)), Kind::Air, "water picked up again, h={h} feet={:?} ground={}", s.rig.body.feet, s.rig.body.on_ground);
            }
        }
        assert!(saved * 2 >= total, "h={h}: {saved}/{total} start heights can be saved");
    }
}

#[test]
fn the_nether_uses_no_water_but_a_block_against_a_wall() {
    let kit = Kit { blocks: 8, water: true, soft: false };
    let mut s = Sim::ground(30.0);
    s.grid.fill((1, Y, 0), (1, Y + 40, 0), Kind::Solid);
    let mut rec = Recovery { fell_from: f64::from(Y) + 30.0, level: Y - 1, ..Recovery::default() };
    for _ in 0..300 {
        let Some((act, c)) = rec.step(&s.grid, &s.rig, Dim::Nether, kit) else { break };
        s.clutch(c, Dim::Nether);
        s.apply(&act);
    }
    assert_eq!(s.water_used, 0);
    assert!(s.damage < 3.0 && s.placed >= 1, "damage {} placed {}", s.damage, s.placed);
}

#[test]
fn a_block_catches_a_bot_knocked_off_an_edge() {
    let mut s = Sim::void(8);
    s.rig.body.feet = Vec3::new(2.5, f64::from(Y), 0.5);
    s.knock(Vec3::new(0.5, 0.36, 0.0));
    let mut rec = Recovery { fell_from: f64::from(Y), level: Y - 1, ..Recovery::default() };
    for _ in 0..60 {
        if let Some((act, c)) = rec.step(&s.grid, &s.rig, Dim::Overworld, Kit { blocks: 8, ..Kit::default() }) {
            s.clutch(c, Dim::Overworld);
            s.apply(&act);
        } else {
            s.apply(&Act::default());
        }
    }
    assert!(!s.fell && s.rig.body.on_ground && s.placed >= 1, "{:?} placed {}", s.rig.body.feet, s.placed);
}

/// Bridge `n` blocks with a hit every `every` ticks: `hits` are (direction, strength, lift).
fn bridge_hit(mode: Mode, n: i32, every: u32, hits: &[((f64, f64), f64, f64)], shield: bool) -> (Sim, Bridge, Recovery) {
    let mut sim = Sim::void(200);
    let mut b = Bridge::new(Opts { mode, shield, ..Opts::default() }, (1, 0), false, n, 200).unwrap();
    let mut rec = Recovery { fell_from: f64::from(Y), level: Y - 1, ..Recovery::default() };
    let mut next = 0;
    while b.stop() == Stop::Running && sim.ticks < 6000 && !sim.fell {
        if sim.ticks % every == every - 1 && next < hits.len() {
            let (d, s, lift) = hits[next];
            sim.knock(crate::world::Vec3::new(d.0 * s, lift, d.1 * s));
            next += 1;
        }
        let kit = Kit { blocks: sim.blocks, ..Kit::default() };
        match rec.step(&sim.grid, &sim.rig, Dim::Overworld, kit) {
            Some((act, c)) => {
                sim.clutch(c, Dim::Overworld);
                sim.apply(&act);
            }
            None => {
                let act = b.step(&sim.rig, &sim.grid, sim.blocks, shield && sim.ticks.is_multiple_of(3));
                sim.apply(&act);
            }
        }
    }
    (sim, b, rec)
}

#[test]
fn ten_knockbacks_while_bridging_cost_no_fall_and_the_bridge_is_finished() {
    let dirs = [(-1.0, 0.0), (0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)];
    let hits: Vec<_> = (0..10).map(|i| (dirs[i % 5], 0.4 + 0.04 * i as f64, if i % 2 == 0 { 0.0 } else { 0.36 })).collect();
    for mode in [Mode::Safe, Mode::Speed] {
        let (sim, b, _) = bridge_hit(mode, 30, 37, &hits, false);
        assert!(!sim.fell && b.stop() == Stop::Done, "{mode:?} fell={} at {:?}", sim.fell, sim.rig.body.feet);
    }
}

#[test]
fn two_skeletons_shooting_do_not_stop_a_shielded_bridge() {
    let hits: Vec<_> = (0..40).map(|i| ((if i % 2 == 0 { -1.0 } else { 0.0 }, if i % 2 == 0 { 0.0 } else { 1.0 }), 0.3, 0.0)).collect();
    let (sim, b, _) = bridge_hit(Mode::Safe, 30, 30, &hits, true);
    assert!(!sim.fell && b.stop() == Stop::Done, "fell={} ticks={} at {:?} placed={} refused={}", sim.fell, sim.ticks, sim.rig.body.feet, sim.placed, b.refused);
}

#[test]
fn refused_placements_fall_back_to_safe_and_nobody_falls() {
    for mode in [Mode::Speed, Mode::Max] {
        let mut sim = Sim::void(100);
        sim.refuse = 30..60;
        let mut b = Bridge::new(Opts { mode, ..Opts::default() }, (1, 0), false, 30, 100).unwrap();
        sim.run(&mut b, 3000);
        assert!(!sim.fell && b.stop() == Stop::Done && b.fell_back && b.refused >= 1, "{mode:?}");
    }
}

#[test]
fn diagonal_bridge_over_void() {
    let mut sim = Sim::void(100);
    let mut b = Bridge::new(Opts { mode: Mode::Speed, ..Opts::default() }, (1, 1), false, 20, 100).unwrap();
    sim.run(&mut b, 3000);
    assert!(!sim.fell && b.stop() == Stop::Done, "{:?}", sim.rig.body.feet);
}

#[test]
fn no_start_without_enough_blocks() {
    assert!(Bridge::new(Opts::default(), (1, 0), false, 30, 29).is_err());
    assert!(Bridge::new(Opts::default(), (1, 0), true, 10, 19).is_err());
}

#[test]
fn stairs_up_over_void_climb_ten_blocks() {
    for mode in [Mode::Safe, Mode::Speed] {
        let mut sim = Sim::void(40);
        let mut b = Bridge::new(Opts { mode, ..Opts::default() }, (1, 0), true, 10, 40).unwrap();
        sim.run(&mut b, 4000);
        assert!(!sim.fell && b.stop() == Stop::Done && sim.rig.body.feet.y > f64::from(Y) + 9.5, "{mode:?} {:?}", sim.rig.body.feet);
    }
}

#[test]
fn flat_ground_start_bridges_without_stalling() {
    for (mode, h) in [(Mode::Max, 0.0), (Mode::Safe, 0.0), (Mode::Max, 3.0)] {
        let mut sim = Sim::ground(h);
        sim.rig.body.on_ground = h == 0.0;
        let mut b = Bridge::new(Opts { mode, shield: true, ..Opts::default() }, (1, 0), false, 20, 100).unwrap();
        sim.run(&mut b, 600);
        assert!(b.stop() == Stop::Done, "{mode:?} h={h} {:?} {:?}", b.stop(), sim.rig.body.feet);
    }
}

#[test]
fn a_bridge_that_cannot_place_gives_up_after_three_seconds() {
    let mut sim = Sim::void(100);
    sim.refuse = 0..u32::MAX;
    let mut b = Bridge::new(Opts { mode: Mode::Max, ..Opts::default() }, (1, 0), false, 20, 100).unwrap();
    let t = sim.run(&mut b, 1000);
    assert!(b.stop() == Stop::Stuck && t < 300 && sim.placed == 0 && !sim.fell, "{:?} {t}", b.stop());
}

/// Live: with skeletons shooting all the time the shield slowdown was applied twice (once in the
/// planner's stride, once when carrying the move out) and a shielded bridge stood still.
#[test]
fn a_shielded_max_bridge_under_constant_arrows_still_moves() {
    let mut sim = Sim::void(100);
    let mut b = Bridge::new(Opts { mode: Mode::Max, shield: true, ..Opts::default() }, (1, 0), false, 30, 100).unwrap();
    while b.stop() == Stop::Running && sim.ticks < 1500 && !sim.fell {
        let act = b.step(&sim.rig, &sim.grid, sim.blocks, true);
        sim.apply(&act);
    }
    assert!(!sim.fell && b.stop() == Stop::Done, "{:?} ticks={} placed={} at {:?}", b.stop(), sim.ticks, sim.placed, sim.rig.body.feet);
}
