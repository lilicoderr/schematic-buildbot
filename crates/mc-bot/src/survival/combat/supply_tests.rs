//! Pure checks of the supply decisions (supply.rs).

use super::bowplay::wants_bow;
use super::grid::TestGrid;
use super::mobs::Hostile;
use super::supply::*;
use super::threat::Strength;
use super::view::{Bow, View};
use crate::world::Vec3;

const IRON: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 };

fn stock(arrows: i32, blocks: i32, wear: Wear) -> Supply {
    Supply { arrows, blocks, food: 20, wear }
}

fn dur(left: i32, max: i32) -> Option<Dur> {
    Some(Dur { left, max })
}

#[test]
fn a_shot_needs_an_arrow_and_a_bow_that_lasts() {
    assert!(!stock(3, 32, Wear::default()).can_afford(Tactic::Bow { shots: 5 }));
    assert!(stock(5, 32, Wear::default()).can_afford(Tactic::Bow { shots: 5 }));
    let old_bow = Wear { bow: dur(2, 384), ..Wear::default() };
    assert!(!stock(30, 32, old_bow).can_afford(Tactic::Bow { shots: 3 }));
}

#[test]
fn walls_leave_the_escape_reserve() {
    assert!(stock(0, 4, Wear::default()).can_afford(Tactic::Blocks { n: 1 }));
    assert!(!stock(0, 3, Wear::default()).can_afford(Tactic::Blocks { n: 1 }));
    assert!(!stock(0, 13, Wear::default()).can_afford(Tactic::WallIn));
    assert!(stock(0, 14, Wear::default()).can_afford(Tactic::WallIn));
}

#[test]
fn a_shield_about_to_break_is_not_raised_for_a_big_hit() {
    assert_eq!((shield_wear(2.9), shield_wear(3.0), shield_wear(6.0)), (0, 4, 7));
    let worn = Wear { shield: dur(5, 336), ..Wear::default() };
    assert!(!adjust(IRON, &worn).shield);
    assert!(adjust(IRON, &Wear { shield: dur(60, 336), ..Wear::default() }).shield);
    assert!(adjust(IRON, &Wear::default()).shield);
}

#[test]
fn a_dying_weapon_is_a_bare_hand_unless_a_spare_waits() {
    let last = Wear { weapon: dur(1, 250), ..Wear::default() };
    assert_eq!(adjust(IRON, &last).weapon_damage, 1.0);
    assert_eq!(adjust(IRON, &Wear { spare_weapon: true, ..last }).weapon_damage, 6.0);
}

#[test]
fn the_sturdy_weapon_is_picked_over_the_nearly_broken_one() {
    let c = [("iron_sword", dur(1, 250)), ("wooden_sword", dur(50, 59))];
    assert_eq!(pick_weapon(&c), Some("wooden_sword"));
    assert_eq!(pick_weapon(&c[..1]), Some("iron_sword"));
}

#[test]
fn long_fights_need_food() {
    let none = Wear::default();
    assert!(stock(0, 0, none).can_afford(Tactic::LongFight { mobs: 3 }));
    assert!(Supply { food: 5, ..stock(0, 0, none) }.can_afford(Tactic::LongFight { mobs: 3 }));
    assert!(!Supply { food: 5, ..stock(0, 0, none) }.can_afford(Tactic::LongFight { mobs: 4 }));
    assert!(Supply { food: 5, ..stock(0, 0, Wear { carried_food: 12, meals: 2, ..none }) }.can_afford(Tactic::LongFight { mobs: 4 }));
    assert!(!stock(0, 0, none).can_afford(Tactic::HealBehindWall));
}

#[test]
fn urgency_grows_as_things_run_out() {
    let full = Wear { weapon: dur(200, 250), shield: dur(300, 336), meals: 3, carried_food: 18, ..Wear::default() };
    let calm = stock(32, 32, full).urgency_to_resupply(true);
    assert!(calm < 0.1, "{calm}");
    assert!(stock(2, 32, full).urgency_to_resupply(true) > 0.6);
    assert!(stock(2, 32, full).urgency_to_resupply(false) < 0.1);
    assert_eq!(stock(32, 32, Wear { weapon: dur(2, 250), ..full }).urgency_to_resupply(true), 1.0);
    assert!(stock(32, 32, Wear { weapon: dur(2, 250), spare_weapon: true, ..full }).urgency_to_resupply(true) < 0.1);
}

#[test]
fn arrows_are_made_four_to_a_set() {
    assert_eq!(arrows_craftable(2, 5, 3), 8);
    assert_eq!(arrows_craftable(0, 5, 3), 0);
}

fn view<'a>(g: &'a TestGrid, mobs: &'a [Hostile], arrows: i32) -> View<'a> {
    let bow = Bow { have: true, arrows, drawn: 0, in_hand: true };
    View { grid: g, feet: Vec3::new(0.5, 64.0, 0.5), mobs, bystanders: &[], projectiles: &[], me: IRON, since_swing: 100, charge: 13, sweeping: true, has_food: true, blocks: 32, bow, wear: Default::default(), eating: 0 }
}

#[test]
fn low_arrows_are_kept_for_skeletons() {
    let g = TestGrid::flat(64);
    let zombie = [Hostile::new(1, 124, Vec3::new(16.5, 64.0, 0.5)).unwrap()];
    let skeleton = [Hostile::new(1, 91, Vec3::new(16.5, 64.0, 0.5)).unwrap()];
    assert!(wants_bow(&view(&g, &zombie, 20)));
    assert!(!wants_bow(&view(&g, &zombie, 4)));
    assert!(wants_bow(&view(&g, &skeleton, 4)));
    assert!(!wants_bow(&view(&g, &skeleton, 0)));
}
