//! Arrow dodging and shield timing in the synthetic server: archers that stand and cannot be
//! killed shoot for 60 seconds (1200 ticks) with vanilla timing and inaccuracy.

use super::grid::TestGrid;
use super::sim::{Outcome, Sim};
use super::threat::Strength;

const SKELETON: i32 = 91;
const NO_SHIELD: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: false, health: 20.0, food: 20 };
const SHIELD: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 };

fn minute(me: Strength, mobs: &'static [(i32, f64, f64)]) -> Outcome {
    let r = Sim::new(TestGrid::flat(64), me, (0.5, 0.5), mobs).with_standing_archers().with_immortal_archers().run(1200);
    println!("DODGE {mobs:?}: {r:?}");
    r
}

#[test]
fn no_shield_one_archer_at_10_blocks_is_never_hit() {
    let r = minute(NO_SHIELD, &[(SKELETON, 10.5, 0.5)]);
    assert!(r.loosed > 0 || r.ticks > 600);
    assert_eq!(r.arrow_hits, 0, "{r:?}");
}

#[test]
fn no_shield_one_archer_at_15_blocks_is_never_hit() {
    assert_eq!(minute(NO_SHIELD, &[(SKELETON, 15.5, 0.5)]).arrow_hits, 0);
}

#[test]
fn no_shield_one_archer_at_20_blocks_is_never_hit() {
    assert_eq!(minute(NO_SHIELD, &[(SKELETON, 20.5, 0.5)]).arrow_hits, 0);
}

#[test]
fn no_shield_three_archers_around_cost_at_most_one_hit() {
    let r = minute(NO_SHIELD, &[(SKELETON, 12.5, 0.5), (SKELETON, -5.5, 11.5), (SKELETON, -5.5, -10.5)]);
    assert!(r.arrow_hits <= 1, "{r:?}");
}

#[test]
fn the_shield_is_up_only_for_arrows_that_are_coming() {
    let r = minute(SHIELD, &[(SKELETON, 12.5, 0.5)]);
    // before: 121 idle ticks (6 held after every block); now at most about a tick per arrow
    // the duel's shield is up for each draw and arrow (about a third of the cycle): half is the bound
    assert!(r.idle_shield <= 20 && r.shield_total < 500, "{r:?}");
    assert!(r.arrow_hits <= 1, "{r:?}");
}
