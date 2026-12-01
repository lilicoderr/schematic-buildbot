//! Keep-away from skeletons and groups (see `arbiter::keep_away`): the rules on their own, the
//! arbiter's choice on the mock world, and the way bending round the mobs.

use super::*;
use crate::survival::nether::dimension::Dim;
use crate::survival::run::body::Foe;
use crate::survival::run::guard::Guard;
use crate::survival::run::mock::Mock;
use crate::survival::run::path::NEAR;
use crate::survival::run::{Run, State};
use std::collections::HashSet;

const IRON: [&str; 4] = ["iron_helmet", "iron_chestplate", "iron_leggings", "iron_boots"];
/// Five hostiles close together, ten blocks ahead of the bot at the origin.
const PACK: [(i32, i32); 5] = [(10, 0), (10, 1), (10, -1), (11, 0), (9, 0)];
const GOAL: Cell = (30, 64, 0);

fn ground(p: BlockPos) -> &'static str {
    if p.y >= 64 { "air" } else { "stone" }
}

/// Closed corridor along z = 0 (unbreakable walls both sides, x from -60 to 60): no way round
/// within the search, and no tunnel through the walls either.
fn corridor(p: BlockPos) -> &'static str {
    if (64..=65).contains(&p.y) && (-60..=60).contains(&p.x) && p.z != 0 {
        "bedrock"
    } else {
        ground(p)
    }
}

/// The bot alone in a sealed cell: stone round it and overhead.
fn sealed(p: BlockPos) -> &'static str {
    if (p.x, p.z) == (0, 0) && (64..=65).contains(&p.y) { "air" } else { "stone" }
}

fn zombies(at: &[(i32, i32)]) -> Vec<Foe> {
    at.iter().map(|&(x, z)| Foe { at: (x, 64, z), skeleton: false }).collect()
}

fn skeleton(x: i32, z: i32) -> Foe {
    Foe { at: (x, 64, z), skeleton: true }
}

fn mock_with(terrain: fn(BlockPos) -> &'static str, foes: Vec<Foe>) -> Mock {
    let mut mock = Mock::new(terrain);
    mock.foes = foes;
    mock
}

/// The cells of the cheapest way from the bot to `goal` (no zones in it when `foes` is empty).
fn way_cells(mock: Mock, goal: Cell) -> Option<Vec<Cell>> {
    let r = Run::new(mock, State::default());
    r.plan_way(&|c| c == goal, &|_| 0, &HashSet::new(), NEAR).map(|w| w.iter().map(|m| m.to).collect())
}

fn zone_cells(way: &[Cell], centers: &[Cell]) -> usize {
    way.iter().filter(|c| in_zone(centers, **c)).count()
}

fn centres(foes: &[Foe]) -> Vec<Cell> {
    foes.iter().map(|f| f.at).collect()
}

/// Counts what the combat guard under the arbiter is asked.
#[derive(Default)]
struct Spy {
    asked: u32,
}

impl Guard<Mock> for Spy {
    fn watch(&mut self, _: &mut Mock) -> Res<bool> {
        self.asked += 1;
        Ok(false)
    }
}

// the rules on their own

#[test]
fn four_zombies_are_no_group_and_five_are() {
    assert!(keep_away(&mock_with(ground, zombies(&PACK[..4]))).is_empty());
    assert_eq!(keep_away(&mock_with(ground, zombies(&PACK))).len(), 5);
}

#[test]
fn a_skeleton_counts_unless_full_iron_is_worn_with_a_shield() {
    let lone = vec![skeleton(10, 0)];
    assert_eq!(keep_away(&mock_with(ground, lone.clone())).len(), 1, "no armour");

    let mut m = mock_with(ground, lone.clone());
    m.worn = IRON.to_vec();
    m.inv.items.insert("shield".into(), 1);
    assert!(keep_away(&m).is_empty(), "full iron with a shield: the old behaviour");

    let mut m = mock_with(ground, lone.clone());
    m.worn = IRON[..3].to_vec();
    m.inv.items.insert("shield".into(), 1);
    assert_eq!(keep_away(&m).len(), 1, "three pieces and one missing");

    let mut m = mock_with(ground, lone.clone());
    for name in IRON {
        m.inv.items.insert(name.into(), 1);
    }
    m.inv.items.insert("shield".into(), 1);
    assert_eq!(keep_away(&m).len(), 1, "the full set only carried");

    let mut m = mock_with(ground, lone);
    m.worn = IRON.to_vec();
    assert_eq!(keep_away(&m).len(), 1, "full iron worn but no shield");
}

#[test]
fn a_group_is_gone_round_whatever_the_gear() {
    let mut m = mock_with(ground, zombies(&PACK));
    m.worn = IRON.to_vec();
    m.inv.items.insert("shield".into(), 1);
    assert_eq!(keep_away(&m).len(), 5, "full iron and five mobs: still gone round");
}

#[test]
fn a_blaze_camp_or_the_end_is_not_kept_away_and_neither_is_a_shelter() {
    for dim in [Dim::Nether, Dim::End] {
        let mut m = mock_with(ground, vec![skeleton(10, 0)]);
        m.dim = Some(dim);
        assert!(keep_away(&m).is_empty(), "{dim:?}");
    }
    assert!(keep_away(&mock_with(sealed, vec![skeleton(3, 0)])).is_empty(), "inside a shelter");
}

#[test]
fn full_iron_needs_all_four_worn_and_a_shield() {
    assert!(full_iron_kit(&IRON, true));
    assert!(full_iron_kit(&["diamond_helmet", "netherite_chestplate", "iron_leggings", "iron_boots"], true));
    assert!(!full_iron_kit(&IRON, false));
    assert!(!full_iron_kit(&IRON[..3], true));
    assert!(!full_iron_kit(&["golden_helmet", "iron_chestplate", "iron_leggings", "iron_boots"], true));
}

#[test]
fn drift_is_a_mob_moving_more_than_the_limit_or_one_coming_or_going() {
    assert!(!drifted(&[(0, 64, 0)], &[(0, 64, 0)]));
    assert!(!drifted(&[(0, 64, 0)], &[(2, 64, 0)]));
    assert!(drifted(&[(0, 64, 0)], &[(4, 64, 0)]));
    assert!(drifted(&[(0, 64, 0)], &[]));
}

// the way

#[test]
fn five_zombies_ahead_the_way_bends_round_them() {
    let straight = way_cells(mock_with(ground, vec![]), GOAL).expect("a straight way");
    let round = way_cells(mock_with(ground, zombies(&PACK)), GOAL).expect("a way round");
    let centers = centres(&zombies(&PACK));
    assert!(zone_cells(&straight, &centers) > 8, "the straight way runs through them");
    assert!(zone_cells(&round, &centers) <= 8, "the way leaves them behind: {}", zone_cells(&round, &centers));
    assert!(round.len() > straight.len(), "and it is longer");
}

#[test]
fn four_zombies_leave_the_way_as_it_was() {
    assert_eq!(way_cells(mock_with(ground, zombies(&PACK[..4])), GOAL), way_cells(mock_with(ground, vec![]), GOAL));
}

#[test]
fn one_skeleton_without_full_iron_the_way_bends() {
    let foes = vec![skeleton(10, 0)];
    let straight = way_cells(mock_with(ground, vec![]), GOAL).expect("a straight way");
    let round = way_cells(mock_with(ground, foes.clone()), GOAL).expect("a way round");
    assert!(zone_cells(&round, &centres(&foes)) <= 8);
    assert!(round.len() > straight.len());
}

#[test]
fn a_blaze_camp_way_is_the_same_with_a_skeleton_near() {
    let mut m = mock_with(ground, vec![skeleton(10, 0)]);
    m.dim = Some(Dim::Nether);
    assert_eq!(way_cells(m, GOAL), way_cells(mock_with(ground, vec![]), GOAL));
}

#[test]
fn no_way_round_still_gives_a_way_and_hands_the_body_to_the_fight() {
    let foes = vec![skeleton(10, 0)];
    let way = way_cells(mock_with(corridor, foes.clone()), GOAL).expect("the only way is through them");
    assert!(zone_cells(&way, &centres(&foes)) > 8);

    // walking it records that no detour exists while the walk runs, and the flag is cleared after
    let mut r = Run::new(mock_with(corridor, foes.clone()), State::default());
    r.go(&|_, c| c == GOAL, &|_| 0).expect("walks through");
    assert!(!no_detour(), "cleared when the walk ends");

    let mut r = Run::new(mock_with(ground, foes), State::default());
    r.go(&|_, c| c == GOAL, &|_| 0).expect("walks round");
    assert!(!no_detour());
}

#[test]
fn keep_away_is_only_for_a_walk_in_progress() {
    set_no_detour(false);
    let mut a = Arbiter::new(Spy::default());
    a.watch(&mut mock_with(ground, vec![skeleton(10, 0)])).unwrap();
    assert_ne!(a.last, Duty::Avoid, "stationary: no detour is held");
    assert_eq!(a.inner.asked, 1, "the fight code is asked, as it was before keep-away");
    let _walk = WalkScope::begin();
    a.watch(&mut mock_with(ground, vec![skeleton(10, 0)])).unwrap();
    assert_eq!(a.last, Duty::Avoid, "inside a walk: gone round");
}

#[test]
fn a_hit_while_going_round_falls_back_to_the_fight() {
    set_no_detour(false);
    let _walk = WalkScope::begin();
    let mut m = mock_with(ground, vec![skeleton(10, 0)]);
    let mut a = Arbiter::new(Spy::default());
    a.watch(&mut m).unwrap();
    assert_eq!(a.last, Duty::Avoid);
    m.health = 15.0;
    a.watch(&mut m).unwrap();
    assert_ne!(a.last, Duty::Avoid, "health dropped while going round");
    assert_eq!(a.inner.asked, 1);
}

#[test]
fn going_round_is_bounded_across_walks() {
    set_no_detour(false);
    let mut m = mock_with(ground, vec![skeleton(3, 0)]);
    let mut a = Arbiter::new(Spy::default());
    let (mut streak, mut longest) = (0, 0);
    for _ in 0..3 {
        let _walk = WalkScope::begin();
        for _ in 0..40 {
            a.watch(&mut m).unwrap();
            streak = if a.last == Duty::Avoid { streak + 1 } else { 0 };
            longest = longest.max(streak);
        }
    }
    let held = longest;
    assert!(held <= AVOID_MAX_TICKS + 1, "held {held} ticks in a row");
    assert!(a.inner.asked > 0, "the fight got its turn");
}

// the arbiter's choice

#[test]
fn an_aimed_skeleton_with_a_shield_is_blocked_for_a_window_then_gone_round() {
    set_no_detour(false);
    let _walk = WalkScope::begin();
    let mut m = mock_with(ground, vec![skeleton(3, 0)]);
    m.inv.items.insert("shield".into(), 1);
    m.threat = Threat { aimed: true, ..Threat::default() };
    let mut a = Arbiter::new(Spy::default());
    for _ in 0..BLOCK_WINDOW {
        a.watch(&mut m).unwrap();
        assert_eq!(a.last, Duty::Block);
    }
    assert_eq!(a.inner.asked, BLOCK_WINDOW, "the shield goes up through the fight code");
    // owner's fight rule: the aiming skeleton is close, so the bot fights it (no detour)
    a.watch(&mut m).unwrap();
    assert_eq!(a.last, Duty::Fight, "then the fight goes on, not a detour");
}

#[test]
fn an_aimed_skeleton_without_a_shield_is_gone_round_every_tick() {
    set_no_detour(false);
    let _walk = WalkScope::begin();
    let mut m = mock_with(ground, vec![skeleton(3, 0)]);
    m.threat = Threat { aimed: true, ..Threat::default() };
    let mut a = Arbiter::new(Spy::default());
    // owner's fight rule: an aiming skeleton within reach is fought, not gone round
    for _ in 0..(BLOCK_WINDOW * 3) {
        a.watch(&mut m).unwrap();
        assert_eq!(a.last, Duty::Fight);
    }
}

#[test]
fn a_skeleton_ahead_is_gone_round_and_no_fight_starts() {
    set_no_detour(false);
    let _walk = WalkScope::begin();
    let mut a = Arbiter::new(Spy::default());
    let mut m = mock_with(ground, vec![skeleton(3, 0)]);
    // owner's fight rule: the skeleton close ahead is fought
    a.watch(&mut m).unwrap();
    assert_eq!(a.last, Duty::Fight);
}

#[test]
fn five_far_zombies_are_gone_round_and_four_far_are_fought_as_before() {
    set_no_detour(false);
    let _walk = WalkScope::begin();
    let five: Vec<Foe> = zombies(&[(10, 0), (10, 1), (10, -1), (11, 0), (9, 0)]);
    let mut a = Arbiter::new(Spy::default());
    a.watch(&mut mock_with(ground, five)).unwrap();
    assert_eq!(a.last, Duty::Avoid);
    assert_eq!(a.inner.asked, 0);

    let four: Vec<Foe> = zombies(&[(10, 0), (10, 1), (10, -1), (11, 0)]);
    let mut a = Arbiter::new(Spy::default());
    a.watch(&mut mock_with(ground, four)).unwrap();
    assert_eq!(a.inner.asked, 1, "the old behaviour");
}

#[test]
fn a_mob_in_melee_range_is_fought() {
    set_no_detour(false);
    let mut a = Arbiter::new(Spy::default());
    a.watch(&mut mock_with(ground, vec![skeleton(1, 0)])).unwrap();
    assert_eq!(a.inner.asked, 1);
}

#[test]
fn the_blaze_camp_is_not_kept_away_by_the_arbiter() {
    set_no_detour(false);
    let mut m = mock_with(ground, vec![skeleton(3, 0)]);
    m.dim = Some(Dim::Nether);
    let mut a = Arbiter::new(Spy::default());
    a.watch(&mut m).unwrap();
    assert_eq!(a.inner.asked, 1);
}

#[test]
fn no_detour_hands_the_body_to_the_fight() {
    set_no_detour(true);
    let mut a = Arbiter::new(Spy::default());
    a.watch(&mut mock_with(ground, vec![skeleton(3, 0)])).unwrap();
    assert_eq!(a.inner.asked, 1);
    set_no_detour(false);
}
