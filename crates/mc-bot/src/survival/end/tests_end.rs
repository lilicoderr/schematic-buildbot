use super::breath::{avoid, in_cloud, shield_fireball};
use super::crystals::{spikes, spikes_with, Spike};
use super::dragon::{part_damage, Phase};
use super::sim_end::ORDER;
use super::world::{head_id, EndWorld, DRAGON_FIREBALL, ENDER_DRAGON, END_CRYSTAL, PHASE_INDEX};
use crate::survival::combat::wire::DataValue;
use super::dragon::{critical, phase};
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
    let s = spikes_with(ORDER)[5];
    assert!(g.kind(BlockPos::new(s.cx, s.top, s.cz)) == Kind::Solid);
    assert!(g.kind(BlockPos::new(s.cx + 2, s.top + 1, s.cz)).is_solid());
    assert!(!g.kind(BlockPos::new(s.cx + 6, s.top + 1, s.cz)).is_solid());
    assert!(!g.kind(BlockPos::new(100, GROUND - 1, 0)).is_solid());
    let sim = Sim::new();
    assert_eq!(sim.crystals.len(), 10);
}

#[test]
fn spike_sites_match_the_wiki_and_the_cage_has_73_bars() {
    let want = [(42, 0), (33, 24), (12, 39), (-13, 39), (-34, 24), (-42, -1), (-34, -25), (-13, -40), (12, -40), (33, -25)];
    let got: Vec<(i32, i32)> = spikes().iter().map(|s| (s.cx, s.cz)).collect();
    let _ = ();
    assert_eq!(got, want);
    let tops: Vec<i32> = spikes().iter().map(|s| s.top).collect();
    assert_eq!(tops, [76, 79, 82, 85, 88, 91, 94, 97, 100, 103]);
    let caged = spikes_with(ORDER).into_iter().find(|s| s.caged).unwrap();
    assert_eq!(caged.cage().len(), 73);
    assert!(caged.cage().iter().all(|&b| caged.in_cage(b)));
    // the site is read off the crystal alone, whatever the shuffle
    let any = spikes_with(ORDER)[4];
    let s = Spike::of(any.crystal_pos()).unwrap();
    assert!(s.same_site(&any) && s.top == any.top);
}

#[test]
fn only_the_head_takes_full_damage() {
    assert_eq!(part_damage(7.0, true), 7.0);
    assert_eq!(part_damage(8.0, false), 3.0);
    assert!((part_damage(0.5, false) - 0.625).abs() < 1e-9);
    assert_eq!(Phase::from_server(6), Phase::Perched);
    assert_eq!(Phase::from_server(3), Phase::Landing);
    assert_eq!(Phase::from_server(8), Phase::Charging);
    assert_eq!(Phase::from_server(0), Phase::Flying);
    assert_eq!(Phase::from_server(4), Phase::Flying);
}

#[test]
fn the_world_follows_entity_packets() {
    let mut w = EndWorld::default();
    w.add(10, ENDER_DRAGON, v(0.5, 90.0, 0.5), 0.0, v(0.0, 0.0, 0.0));
    w.add(20, END_CRYSTAL, v(42.5, 77.0, 0.5), 0.0, v(0.0, 0.0, 0.0));
    w.add(21, END_CRYSTAL, v(12.5, 80.0, 39.5), 0.0, v(0.0, 0.0, 0.0));
    w.add(30, DRAGON_FIREBALL, v(0.5, 80.0, 0.5), 0.0, v(0.0, 0.0, 1.0));
    assert_eq!(head_id(10), 11);
    assert_eq!(w.crystals(|_| false).len(), 2);
    w.remove(20);
    assert_eq!(w.destroyed, vec![20]);
    assert_eq!(w.crystals(|p| p.z > 30.0).iter().filter(|c| c.caged).count(), 1);
    assert_eq!(w.phase(), None);
    w.data(10, &[(PHASE_INDEX, DataValue::Int(5))]);
    assert_eq!(w.phase(), Some(Phase::Perched));
    w.data(99, &[(PHASE_INDEX, DataValue::Int(8))]);
    assert_eq!(w.phase(), Some(Phase::Perched));
    w.moved(10, |p| v(p.x + 1.0, p.y, p.z), Some(90.0));
    let d = w.dragon().unwrap();
    assert!((d.pos.x - 1.5).abs() < 1e-9 && d.head.x > d.pos.x + 6.0);
    w.tick();
    assert!(w.fireballs()[0].pos.z > 0.5);
    w.remove(10);
    assert!(w.dragon().is_none() && w.phase().is_none());
}

#[test]
fn the_pumpkin_goes_on_for_many_endermen_and_the_bow_price_is_a_setting() {
    use crate::survival::combat::end_live::{put_pumpkin_on, PumpkinPolicy};
    let p = PumpkinPolicy { endermen: 3, aim_with_pumpkin: true };
    assert!(put_pumpkin_on(&p, 3, true, false, true));
    assert!(!put_pumpkin_on(&p, 2, true, false, false));
    assert!(!put_pumpkin_on(&p, 5, false, false, false));
    assert!(!put_pumpkin_on(&p, 5, true, true, false));
    let keep_aim = PumpkinPolicy { aim_with_pumpkin: false, ..p };
    assert!(!put_pumpkin_on(&keep_aim, 5, true, false, true));
    assert!(put_pumpkin_on(&keep_aim, 5, true, false, false));
    assert!(!put_pumpkin_on(&PumpkinPolicy { endermen: 0, ..p }, 9, true, false, false));
}

#[test]
fn walking_goes_around_a_pillar() {
    use super::route::{next_step, straight_ok};
    let g = EndGrid::new();
    // the pillar at (-34, -25) lies between these two points on the island
    let (a, b) = (v(-34.5, 64.0, -10.5), v(-34.5, 64.0, -45.5));
    assert!(!straight_ok(&g, a, b));
    let mut p = a;
    for _ in 0..400 {
        let n = next_step(&g, p, b);
        let d = p.horiz_dist(n);
        if d < 0.05 {
            break;
        }
        let k = 0.5f64.min(d) / d;
        p = v(p.x + (n.x - p.x) * k, 64.0, p.z + (n.z - p.z) * k);
        assert!(!g.kind(BlockPos::new(p.x.floor() as i32, 64, p.z.floor() as i32)).is_solid(), "inside a pillar at {p:?}");
        if p.horiz_dist(b) < 0.6 {
            break;
        }
    }
    assert!(p.horiz_dist(b) < 0.6, "stopped at {p:?}");
}
