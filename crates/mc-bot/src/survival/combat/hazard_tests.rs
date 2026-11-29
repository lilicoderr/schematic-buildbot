//! Cliffs, lava and mobs that are busy with somebody else.

use super::field::near_drop;
use super::grid::{Kind, TestGrid};
use super::mobs::Hostile;
use super::tactics::decide;
use super::threat::Strength;
use super::view::{Decision, Memory, View, Why};
use crate::world::Vec3;

const STONE: Strength = Strength { weapon_damage: 5.0, armor_points: 0, shield: true, health: 20.0, food: 20 };

fn zombie(id: i32, x: f64, z: f64) -> Hostile {
    Hostile::new(id, 124, Vec3::new(x, 64.0, z)).unwrap()
}

fn view<'a>(grid: &'a TestGrid, mobs: &'a [Hostile], feet: Vec3) -> View<'a> {
    View { grid, feet, mobs, bystanders: &[], players: &[], me: STONE, since_swing: 0, charge: 13, sweeping: true, spare: true, has_food: false, blocks: 32 }
}

#[test]
fn a_drop_or_lava_one_knockback_away_is_noticed() {
    let mut g = TestGrid::flat(64);
    g.fill((3, 40, -8), (8, 63, 8), Kind::Air);
    assert!(near_drop(&g, (2, 64, 0)) && near_drop(&g, (1, 64, 0)));
    assert!(!near_drop(&g, (0, 64, 0)));
    // behind a wall the drop cannot be reached
    g.fill((2, 64, -8), (2, 66, 8), Kind::Solid);
    assert!(!near_drop(&g, (1, 64, 0)));
    let mut g = TestGrid::flat(64);
    g.fill((2, 63, 0), (2, 63, 0), Kind::Hazard);
    assert!(near_drop(&g, (0, 64, 0)));
}

#[test]
fn the_bot_leaves_an_edge_before_a_mob_reaches_it() {
    let mut g = TestGrid::flat(64);
    g.fill((-12, 40, -12), (-3, 63, 12), Kind::Air);
    let feet = Vec3::new(-1.5, 64.0, 0.5);
    let mobs = [zombie(1, 2.5, 0.5)];
    match decide(&view(&g, &mobs, feet), &mut Memory::default()) {
        Decision::Move { path, why: Why::Edge, .. } => assert!(!near_drop(&g, *path.last().unwrap()), "{path:?}"),
        other => panic!("{other:?}"),
    }
    // nothing near enough to push: no reason to move
    let far = [zombie(1, 12.5, 0.5)];
    assert!(!matches!(decide(&view(&g, &far, feet), &mut Memory::default()), Decision::Move { why: Why::Edge, .. }));
}

#[test]
fn beside_a_player_the_strike_is_asked_for_only_with_a_weapon_that_does_not_sweep_at_hand() {
    let g = TestGrid::flat(64);
    let mobs = [zombie(1, 2.8, 0.5)];
    let player = [Vec3::new(2.8, 64.0, 1.9)];
    let mut v = view(&g, &mobs, Vec3::new(0.5, 64.0, 0.5));
    (v.since_swing, v.bystanders) = (20, &player);
    // the hands answer this strike by taking the axe: `Fighter::strike` checks the sweep again
    assert!(matches!(decide(&v, &mut Memory::default()), Decision::Strike { id: 1, .. }));
    v.spare = false;
    assert!(!matches!(decide(&v, &mut Memory::default()), Decision::Strike { .. }));
}

#[test]
fn a_tight_crowd_that_never_comes_is_gone_to_in_the_end() {
    // they stand around somebody else and do not move
    let g = TestGrid::flat(64);
    let mobs = [zombie(1, 4.5, 0.5), zombie(2, 5.0, 1.6), zombie(3, 5.0, -0.6), zombie(4, 5.6, 0.5)];
    let mut v = view(&g, &mobs, Vec3::new(0.5, 64.0, 0.5));
    v.since_swing = 20;
    let mut mem = Memory::default();
    let moved = (0..300).any(|_| matches!(decide(&v, &mut mem), Decision::Move { why: Why::Approach, .. }));
    assert!(moved);
}
