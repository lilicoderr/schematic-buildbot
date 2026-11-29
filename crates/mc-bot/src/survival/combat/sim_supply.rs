//! Fights with short supplies: the simulator spends arrows, blocks and durability, and these
//! check what the bot does about it. Not live proof.

use super::grid::TestGrid;
use super::sim::{End, Outcome, Sim};
use super::supply::{Dur, Wear};
use super::threat::Strength;

const ZOMBIE: i32 = 124;
const SKELETON: i32 = 91;
const IRON: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 };
const STONE: Strength = Strength { weapon_damage: 5.0, armor_points: 0, shield: true, health: 20.0, food: 20 };

fn go(sim: Sim) -> Outcome {
    let r = sim.run(1500);
    println!("SIM supply: {r:?}");
    r
}

fn dur(left: i32, max: i32) -> Option<Dur> {
    Some(Dur { left, max })
}

#[test]
fn three_arrows_against_skeletons_are_spent_and_the_sword_finishes() {
    let mobs = [(SKELETON, 18.5, 4.5), (SKELETON, 20.5, -3.5), (SKELETON, 22.5, 0.5)];
    let r = go(Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).with_bow(3));
    assert!(r.end != End::Died, "{r:?}");
    assert!(r.loosed <= 3, "{r:?}");
}

#[test]
fn few_arrows_are_not_spent_on_zombies() {
    let mobs = [(ZOMBIE, 22.5, 0.5), (ZOMBIE, 22.5, 3.5)];
    let r = go(Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).with_bow(4));
    assert!(r.end == End::Won, "{r:?}");
    assert_eq!(r.loosed, 0, "{r:?}");
}

#[test]
fn a_shield_at_five_durability_stays_down_and_unspent() {
    let wear = Wear { shield: dur(5, 336), ..Wear::default() };
    let r = go(Sim::new(TestGrid::flat(64), STONE, (0.5, 0.5), &[(SKELETON, 12.5, 4.5), (SKELETON, 12.5, -3.5)]).with_wear(wear));
    // no shield means arrows get through: only the unspent shield is asserted, not the outcome
    assert_eq!(r.wear.shield, dur(5, 336), "the worn shield took a hit: {r:?}");
}

#[test]
fn four_blocks_allow_one_wall_and_three_none() {
    let hurt = Strength { health: 11.0, ..STONE };
    let mut placed = [0, 0];
    for (i, blocks) in [3, 4].into_iter().enumerate() {
        for (a, b) in [(12.5, -12.5), (14.5, -10.5)] {
            let mut sim = Sim::new(TestGrid::flat(64), hurt, (0.5, 0.5), &[(SKELETON, a, 0.5), (SKELETON, b, 0.5)]);
            sim.blocks = blocks;
            let r = go(sim);
            assert!(blocks - r.placed as i32 >= 3, "the escape reserve was spent: {r:?}");
            placed[i] += r.placed;
        }
    }
    assert_eq!(placed[0], 0, "walled with only the reserve left");
    assert!(placed[1] >= 1, "never walled with 4 blocks");
}

#[test]
fn a_worn_sword_gives_way_to_the_spare() {
    let wear = Wear { weapon: dur(4, 250), spare_weapon: true, ..Wear::default() };
    let mobs = [(ZOMBIE, 10.5, 0.5), (ZOMBIE, 11.5, 3.5), (ZOMBIE, 9.5, -4.5)];
    let r = go(Sim::new(TestGrid::flat(64), IRON, (0.5, 0.5), &mobs).with_wear(wear));
    assert!(r.end == End::Won, "{r:?}");
    assert!(!r.wear.spare_weapon && r.wear.weapon.is_some_and(|w| w.left > 0), "never swapped: {r:?}");
}
