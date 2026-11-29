//! Plan B on synthetic worlds: pillar, air box, lava, breakout and the push-then-place walling.
//! Not live proof.

use super::grid::{Kind, TestGrid};
use super::mobs::Hostile;
use super::planb::place_or_push;
use super::sim::{End, Sim};
use super::sim_mobs::Actor;
use super::threat::Strength;
use super::view::{Decision, View};
use crate::world::{BlockPos, Vec3};

const ZOMBIE: i32 = 124;
const SKELETON: i32 = 91;
const SPIDER: i32 = 100;
const CREEPER: i32 = 23;
const IRON: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 };

fn ring(kind: i32, n: usize, r: f64) -> Vec<(i32, f64, f64)> {
    (0..n).map(|i| {
        let a = i as f64 / n as f64 * std::f64::consts::TAU + 0.3;
        (kind, 0.5 + r * a.cos(), 0.5 + r * a.sin())
    }).collect()
}

#[test]
fn six_zombies_make_the_bot_pillar_up_unhurt() {
    let mobs = ring(ZOMBIE, 6, 9.0);
    let r = Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).run(500);
    println!("SIM pillar: {r:?}");
    assert!(r.end != End::Died && r.taken == 0.0, "{r:?}");
    assert!(r.placed >= 3 && r.feet.y >= 66.99, "{r:?}");
}

#[test]
fn eight_archers_are_met_by_the_air_box_or_die() {
    let mobs = ring(SKELETON, 8, 9.0);
    let r = Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).with_bow(0).run(900);
    println!("SIM air box: {r:?}");
    assert!(r.end != End::Died, "{r:?}");
    assert!(r.placed >= 12, "{r:?}");
}

#[test]
fn lava_in_a_choke_burns_the_queue_of_zombies() {
    let mut g = TestGrid::flat(65);
    g.fill((6, 64, 0), (18, 64, 0), Kind::Air);
    g.fill((6, 65, 1), (18, 65, 1), Kind::Solid);
    g.fill((6, 65, -1), (18, 65, -1), Kind::Solid);
    let mobs: Vec<(i32, f64, f64)> = (0..5).map(|i| (ZOMBIE, 12.5 + f64::from(i), 0.5)).collect();
    let mut sim = Sim::new(g, IRON, (3.5, 0.5), &mobs).with_lava();
    for a in &mut sim.mobs {
        a.mob.pos.y = 64.0;
    }
    let r = sim.run(600);
    println!("SIM lava: {r:?}");
    assert!(r.end != End::Died && r.taken == 0.0 && !r.wear.lava_bucket && r.nearest > 1e300, "{r:?}");
}

#[test]
fn surrounded_by_zombies_and_spiders_the_bot_is_out_in_two_seconds() {
    let mobs = ring(ZOMBIE, 5, 1.6);
    let r = Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).run(40);
    println!("SIM breakout: {r:?}");
    assert!(r.end != End::Died && r.nearest >= 3.0, "{r:?}");
    // five zombies and two spiders: out of the ring as well (spiders walk at 4 blocks a second,
    // a sprint is 5.6)
    let mut mobs = ring(ZOMBIE, 5, 1.6);
    mobs.extend(ring(SPIDER, 2, 1.7).into_iter().map(|m| (m.0, m.1 + 0.2, m.2)));
    let r = Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).run(40);
    println!("SIM breakout spiders: {r:?}");
    assert!(r.end != End::Died && r.nearest >= 3.0, "{r:?}");
}

#[test]
fn the_breakout_goes_away_from_a_creeper() {
    let mut mobs = ring(ZOMBIE, 4, 1.6);
    mobs.push((CREEPER, 3.5, 0.5));
    let r = Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).run(60);
    println!("SIM creeper breakout: {r:?}");
    // the way out is 90 degrees or more away from the creeper (it stands in +x)
    assert!(r.end != End::Died && r.blasts == 0 && r.feet.x - 0.5 <= 0.0, "{r:?}");
}

fn view<'a>(grid: &'a TestGrid, mobs: &'a [Hostile], charged: bool) -> View<'a> {
    View { grid, feet: Vec3::new(0.5, 64.0, 0.5), mobs, bystanders: &[], projectiles: &[], me: IRON, since_swing: if charged { 20 } else { 0 }, charge: 13, sweeping: true, has_food: false, blocks: 32, bow: Default::default(), wear: Default::default(), eating: 0 }
}

#[test]
fn a_mob_in_the_wall_cell_is_knocked_back_then_the_block_goes_in() {
    let g = TestGrid::flat(64);
    let at = BlockPos::new(1, 64, 0);
    let z = Hostile::new(1, ZOMBIE, Vec3::new(1.5, 64.0, 0.5)).unwrap();
    let mobs = [z.clone()];
    assert!(matches!(place_or_push(&view(&g, &mobs, true), at), Some(Decision::Strike { id: 1, sprint: true, .. })));
    assert!(matches!(place_or_push(&view(&g, &mobs, false), at), Some(Decision::Hold { .. })));
    let mut a = Actor::new(z);
    a.hurt(&g, Vec3::new(0.5, 64.0, 0.5), true);
    let after = [a.mob.clone()];
    assert!(matches!(place_or_push(&view(&g, &after, true), at), Some(Decision::Place { .. })));
    let crowd: Vec<Hostile> = (0..4).map(|i| Hostile::new(i, ZOMBIE, Vec3::new(1.5 + 0.3 * f64::from(i), 64.0, 0.5)).unwrap()).collect();
    assert_eq!(place_or_push(&view(&g, &crowd, true), at), None, "too many mobs: pushing is pointless");
}

#[test]
fn six_spiders_are_kept_out_by_the_roofed_box() {
    let mobs = ring(SPIDER, 6, 9.0);
    let r = Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).run(900);
    println!("SIM spider box: {r:?}");
    assert!(r.end != End::Died && r.placed >= 18 && r.taken <= 10.0, "{r:?}");
}

#[test]
fn from_the_tower_the_bow_thins_the_zombies() {
    let mobs = ring(ZOMBIE, 6, 9.0);
    let r = Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).with_bow(40).run(1500);
    println!("SIM tower bow: {r:?}");
    assert!(r.end != End::Died && r.taken == 0.0 && r.loosed >= 1, "{r:?}");
}

#[test]
fn coming_down_opens_a_side_and_steps_off() {
    use super::pillar::descend;
    let mut g = TestGrid::flat(64);
    g.fill((0, 64, 0), (0, 65, 0), Kind::Build);
    let mut v = view(&g, &[], true);
    v.feet = Vec3::new(0.5, 66.0, 0.5);
    assert!(matches!(descend(&v), Some(Decision::Move { .. })), "an open tower is just stepped off");
    g.fill((1, 66, 0), (1, 67, 0), Kind::Build);
    g.fill((-1, 66, 0), (-1, 67, 0), Kind::Build);
    g.fill((0, 66, 1), (0, 67, 1), Kind::Build);
    g.fill((0, 66, -1), (0, 67, -1), Kind::Build);
    let mut v = view(&g, &[], true);
    v.feet = Vec3::new(0.5, 66.0, 0.5);
    assert!(matches!(descend(&v), Some(Decision::Open { at }) if at.y == 67), "the head cell goes first");
}
