use super::breath::{avoid, in_cloud, shield_fireball};
use super::crystals::{spikes, Spike};
use super::dragon::{critical, phase, Phase};
use super::endermen::{safe_look, stares_at};
use super::sim_end::{EndGrid, Sim, GROUND};
use crate::survival::combat::grid::Grid;
use super::void::{edge_distance, guard_block, safe_stand};
use super::{Cloud, DragonSeen, EndAct};
use crate::survival::combat::grid::{Kind, TestGrid};
use crate::survival::combat::projectile::{Kind as PK, Projectile};
use crate::world::{BlockPos, Vec3};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

#[test]
fn ten_pillars_two_caged_rising_by_three() {
    let s = spikes();
    assert_eq!(s.len(), 10);
    assert_eq!(s.iter().filter(|p| p.caged).count(), 2);
    assert_eq!(s[0].top, 76);
    assert_eq!(s[9].top, 103);
    assert_eq!(s[9].radius, 5);
    assert!(Spike::of(s[3].crystal_pos()).is_some());
}

#[test]
fn the_void_edge_is_measured_and_guarded() {
    let mut g = TestGrid::flat(64);
    g.fill((5, 0, -20), (30, 63, 20), Kind::Air); // a gap in the floor from x = 5
    assert!(edge_distance(&g, v(3.5, 64.0, 0.5), 6) < 3.0);
    assert!(!safe_stand(&g, v(3.5, 64.0, 0.5), 3.0));
    assert!(safe_stand(&g, v(-8.5, 64.0, 0.5), 3.0));
    // right at the rim a block is put into the gap
    let a = guard_block(&g, v(4.5, 64.0, 0.5));
    assert_eq!(a, Some(EndAct::Place { at: BlockPos::new(5, 63, 0) }));
}

#[test]
fn staring_at_an_enderman_is_detected_and_avoided() {
    let g = TestGrid::flat(64);
    let me = v(0.5, 64.0, 0.5);
    let m = v(0.5, 64.0, 10.5);
    // enderman's eye is at 2.55 above its feet: look level-ish at it
    assert!(stares_at(&g, me, 0.0, -((2.55 - 1.62) / 10.0f64).atan().to_degrees() as f32, m, false));
    assert!(!stares_at(&g, me, 0.0, -((2.55 - 1.62) / 10.0f64).atan().to_degrees() as f32, m, true));
    assert!(!stares_at(&g, me, 90.0, 0.0, m, false));
    let (y, p) = safe_look(&g, me, 0.0, -5.0, &[m], false);
    assert!(!stares_at(&g, me, y, p, m, false));
}

#[test]
fn breath_is_avoided_and_fireballs_shielded() {
    let g = TestGrid::flat(64);
    let cl = [Cloud { pos: v(0.5, 64.0, 0.5), radius: 3.0 }];
    assert!(in_cloud(v(2.0, 64.0, 0.5), &cl));
    assert!(!in_cloud(v(9.0, 64.0, 0.5), &cl));
    match avoid(&g, v(1.0, 64.0, 0.5), &cl) {
        Some(EndAct::Walk { to }) => assert!(!in_cloud(to, &cl)),
        o => panic!("{o:?}"),
    }
    assert_eq!(avoid(&g, v(9.0, 64.0, 0.5), &cl), None);
    let fb = Projectile { id: 1, kind: PK::Fireball, pos: v(0.5, 65.6, 20.5), vel: v(0.0, 0.0, -1.0) };
    assert!(matches!(shield_fireball(v(0.5, 64.0, 0.5), &[fb]), Some(EndAct::Shield { .. })));
    assert_eq!(shield_fireball(v(40.5, 64.0, 0.5), &[fb]), None);
}

#[test]
fn the_phase_is_read_from_motion() {
    let me = v(0.5, 64.0, 30.5);
    let fly = DragonSeen { pos: v(35.0, 90.0, 0.0), vel: v(0.0, 0.0, 0.7), head: v(35.0, 90.0, 6.0) };
    assert_eq!(phase(&fly, me), Phase::Flying);
    let sit = DragonSeen { pos: v(0.5, 66.0, 0.5), vel: v(0.0, 0.0, 0.0), head: v(0.5, 66.0, 7.0) };
    assert_eq!(phase(&sit, me), Phase::Perched);
    let land = DragonSeen { pos: v(0.5, 80.0, 0.5), vel: v(0.0, -0.4, 0.0), head: v(0.5, 80.0, 7.0) };
    assert_eq!(phase(&land, me), Phase::Landing);
    let charge = DragonSeen { pos: v(0.5, 70.0, 12.5), vel: v(0.0, 0.0, 1.6), head: v(0.5, 70.0, 18.0) };
    assert_eq!(phase(&charge, me), Phase::Charging);
    assert!(critical(-0.3, false) && !critical(0.0, true));
}

#[test]
fn the_sim_island_has_pillars_cages_and_a_void() {
    let g = EndGrid::new();
    let s = spikes()[1];
    assert!(g.kind(BlockPos::new(s.cx, s.top, s.cz)) == Kind::Solid);
    assert!(g.kind(BlockPos::new(s.cx + 2, s.top + 1, s.cz)).is_solid());
    assert!(!g.kind(BlockPos::new(s.cx + 6, s.top + 1, s.cz)).is_solid());
    assert!(!g.kind(BlockPos::new(100, GROUND - 1, 0)).is_solid());
    let sim = Sim::new();
    assert_eq!(sim.crystals.len(), 10);
}
