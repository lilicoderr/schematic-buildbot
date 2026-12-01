//! Hunting, breeding and crops: the pure choices, and the loop on a mock pasture.

use super::body::Animal;
use super::farm::{breed_pair, crop_of, seed_to_sow, tillable};
use super::hunt::{choose, drops_of, safe_spot, KEEP};
use super::mock::{Mock, MockAnimal};
use super::task::next_task_with;
use super::{Body, Outcome, Run, State};
use crate::survival::plan::{plan, Inventory};
use crate::watchdog::{watchdog, Watchdog};
use crate::world::BlockPos;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

fn animal(id: i32, species: &'static str, at: (i32, i32, i32)) -> Animal {
    Animal { id, species, at, baby: false, named: false, white: true }
}

fn herd(n: i32, species: &'static str) -> Vec<Animal> {
    (0..n).map(|i| animal(i + 1, species, (i * 2, 64, 5))).collect()
}

fn anywhere(_: (i32, i32, i32)) -> bool {
    true
}

#[test]
fn the_nearest_grown_animal_is_chosen_and_two_are_always_left() {
    let mut cows = herd(4, "cow");
    let pick = choose(&cows, (6, 64, 0), &["cow"], false, KEEP, &anywhere);
    assert_eq!(pick.map(|a| a.id), Some(4), "nearest to x = 6");
    cows.truncate(2);
    assert!(choose(&cows, (0, 64, 0), &["cow"], false, KEEP, &anywhere).is_none(), "the last two breed");
    assert!(choose(&herd(3, "cow"), (0, 64, 0), &["pig"], false, KEEP, &anywhere).is_none(), "wrong species");
}

#[test]
fn named_young_and_off_white_animals_are_not_prey() {
    let mut cows = herd(5, "cow");
    cows[0].named = true;
    cows[1].baby = true;
    let ids: Vec<i32> = (0..3).filter_map(|_| choose(&cows, (0, 64, 5), &["cow"], false, 2, &anywhere).map(|a| a.id)).collect();
    assert_eq!(ids, [3, 3, 3], "the named cow at the feet and the calf are passed over");
    let mut sheep = herd(4, "sheep");
    sheep[0].white = false;
    assert_eq!(choose(&sheep, (0, 64, 5), &["sheep"], true, 2, &anywhere).map(|a| a.id), Some(2));
    assert_eq!(choose(&sheep, (0, 64, 5), &["sheep"], false, 2, &anywhere).map(|a| a.id), Some(1));
}

#[test]
fn only_huntable_species_exist_for_the_body() {
    // the Body hands out `species` strings of the five animals only; players, villagers, wolves,
    // cats, parrots and iron golems have no entry to choose
    let all = ["cow", "pig", "sheep", "chicken", "rabbit"];
    for p in crate::survival::plan::hunt::passive_species() {
        assert!(all.contains(&p));
    }
    let pets = ["wolf", "cat", "parrot", "villager", "iron_golem", "player"];
    assert!(pets.iter().all(|p| drops_of(&[p.to_string()]).is_empty()));
}

fn ground(p: BlockPos) -> &'static str {
    match p.y {
        y if y >= 64 => "air",
        63 => "grass_block",
        60..=62 => "dirt",
        _ => "stone",
    }
}

/// A pond and a ledge: 3x3 water at x 6..=8, a pit at x = -12.
fn pasture(p: BlockPos) -> &'static str {
    if (6..=8).contains(&p.x) && (0..=2).contains(&p.z) && p.y == 63 {
        return "water";
    }
    if p.x <= -12 && (50..=63).contains(&p.y) {
        return "air";
    }
    ground(p)
}

#[test]
fn water_and_ledges_are_no_place_to_chase() {
    let view = |p: BlockPos| Some(pasture(p));
    assert!(safe_spot(&view, (0, 64, 8)));
    assert!(!safe_spot(&view, (5, 64, 1)), "beside the pond");
    assert!(!safe_spot(&view, (8, 63, 1)), "in the water");
    assert!(!safe_spot(&view, (-11, 64, 0)), "at the edge of a drop");
    assert!(!safe_spot(&|_| None, (0, 64, 0)), "unknown ground");
}

fn bound() -> Watchdog {
    watchdog(170)
}

thread_local! {
    static BOUND: std::cell::RefCell<Option<Watchdog>> = const { std::cell::RefCell::new(None) };
}

fn run(mock: Mock) -> Run<Mock> {
    let mut run = Run::new(mock, State::default());
    run.deadline = Some(Instant::now() + Duration::from_secs(150));
    BOUND.with(|b| *b.borrow_mut() = Some(bound()));
    run
}

fn want(item: &str, n: u32) -> BTreeMap<String, u32> {
    BTreeMap::from([(item.to_string(), n)])
}

fn field(cows: i32) -> Mock {
    let mut mock = Mock::new(pasture);
    mock.animals = (0..cows).map(|i| MockAnimal::new(i + 1, "cow", (-8 + i, 64, 4))).collect();
    mock
}

#[test]
fn the_loop_hunts_beef_cooks_it_and_leaves_the_breeding_pair_and_the_named() {
    let mut mock = field(5);
    mock.animals.push(MockAnimal { named: true, ..MockAnimal::new(99, "cow", (-3, 64, -4)) });
    // a furnace and its fuel, so the raw meat in the bag is cooked as the food loop wants
    mock.inv.add("furnace", 1, None);
    mock.inv.add("coal", 4, None);
    let mut r = run(mock);
    assert_eq!(r.run(&want("cooked_beef", 4)), Outcome::Done);
    assert!(r.body.count("cooked_beef") >= 4);
    assert!(r.body.swings > 0);
    assert!(r.body.animals.iter().any(|a| a.id == 99), "the named cow lives");
    assert!(r.body.animals.iter().filter(|a| !a.baby).count() >= 2, "{:?}", r.body.animals);
}

#[test]
fn monsters_are_not_hunted_unless_allowed_and_it_is_night() {
    let p = plan(&want("bone", 2), &Inventory::default());
    assert!(next_task_with(&p, false).is_none());
    assert!(next_task_with(&p, true).is_some());
    let mut r = run(field(0));
    assert!(matches!(r.run(&want("bone", 2)), Outcome::NeedsPerson(_)));
}

#[test]
fn hunger_with_game_in_sight_makes_the_meal_the_plan() {
    let mut mock = field(4);
    mock.hunger = 8;
    let r = run(mock);
    let meal = r.food_first().expect("hungry, nothing to eat, cows near");
    assert_eq!(meal, want("cooked_beef", 4));
    let mut fed = field(4);
    fed.hunger = 8;
    fed.inv.add("bread", 2, None);
    assert!(run(fed).food_first().is_none(), "there is food to eat already");
    assert!(run(field(4)).food_first().is_none(), "not hungry");
    let mut bare = Mock::new(pasture);
    bare.hunger = 8;
    assert!(run(bare).food_first().is_none(), "nothing to hunt");
}

#[test]
fn seeds_are_sown_but_two_carrots_are_kept_to_eat() {
    let inv = |s: &str| Inventory::parse(s).unwrap();
    assert_eq!(seed_to_sow(&inv("wheat_seeds 1")), Some("wheat_seeds"));
    assert_eq!(seed_to_sow(&inv("carrot 2")), None);
    assert_eq!(seed_to_sow(&inv("carrot 5\nwheat_seeds 1")), Some("carrot"));
    assert_eq!(crop_of("beetroots"), Some(("beetroot_seeds", 3)));
    assert_eq!(crop_of("wheat"), Some(("wheat_seeds", 7)));
    assert_eq!(crop_of("stone"), None);
}

#[test]
fn only_soil_next_to_water_is_tilled() {
    let view = |p: BlockPos| Some(pasture(p));
    let found = tillable(&view, (4, 64, 1));
    assert!(!found.is_empty());
    assert!(found.iter().all(|p| p.y == 63 && matches!(pasture(*p), "grass_block")));
    assert!(found.iter().all(|p| (p.x - 7).abs() <= 6 && (p.z - 1).abs() <= 5), "within four blocks of the pond");
    assert!(tillable(&|p| Some(ground(p)), (4, 64, 1)).is_empty(), "no water, no field");
}

#[test]
fn a_pair_is_bred_only_with_the_right_food() {
    let cows = herd(3, "cow");
    let none = Inventory::default();
    assert!(breed_pair(&cows, &none).is_none());
    let wheat = Inventory::parse("wheat 2").unwrap();
    assert_eq!(breed_pair(&cows, &wheat), Some((1, 2, "wheat")));
    assert!(breed_pair(&herd(1, "cow"), &wheat).is_none(), "one cow cannot breed");
    assert!(breed_pair(&herd(6, "cow"), &wheat).is_none(), "the herd is big enough");
    let mut named = herd(2, "cow");
    named[0].named = true;
    assert!(breed_pair(&named, &wheat).is_none());
}

#[test]
fn hungry_with_wheat_the_cows_are_fed_once_per_pause() {
    let mut mock = field(3);
    mock.inv.add("wheat", 4, None);
    let mut r = run(mock);
    r.food_chores().unwrap();
    assert_eq!(r.body.fed.len(), 2, "{:?}", r.body.fed);
    r.chores_at = None;
    r.food_chores().unwrap();
    assert_eq!(r.body.fed.len(), 2, "the pause is not over");
}

#[test]
fn a_field_is_tilled_sown_grown_and_harvested() {
    let mut mock = Mock::new(pasture);
    mock.feet = (3, 64, 1);
    mock.inv.add("wheat_seeds", 4, None);
    mock.inv.add("stone_hoe", 1, Some(100));
    let mut r = run(mock);
    r.food_chores().unwrap();
    let planted: Vec<BlockPos> = r.body.ages.keys().copied().collect();
    assert!(!planted.is_empty(), "something was sown");
    assert!(planted.iter().all(|p| r.body.block(p.below()) == Some("farmland")));
    for age in r.body.ages.values_mut() {
        *age = 7;
    }
    r.chores_at = None;
    r.food_chores().unwrap();
    assert!(r.body.count("wheat") >= 1, "{:?}", r.body.carried().items);
    assert!(!r.body.ages.is_empty(), "the plots were sown again");
}

#[test]
fn cooking_the_raw_meat_held_does_not_ask_for_more_hunting() {
    let mut mock = Mock::new(pasture);
    mock.inv.add("beef", 2, None);
    mock.inv.add("furnace", 1, None);
    mock.inv.add("coal", 4, None);
    let r = run(mock);
    let p = r.current_plan(&want("cooked_beef", 4));
    let hunted: u32 = p.tasks.iter().filter_map(|t| match &t.action {
        crate::survival::plan::Action::Hunt { item, count, .. } if item == "beef" => Some(*count),
        _ => None,
    }).sum();
    assert_eq!(hunted, 2, "four cooked beef, two raw already in the bag");
}

#[test]
fn a_herd_beats_a_loner_a_little_farther_away_but_distance_still_wins_by_far() {
    let mut a = vec![animal(1, "cow", (0, 64, 4))];
    a.extend((0..3).map(|i| animal(10 + i, "cow", (4 + i, 64, 0))));
    assert_eq!(choose(&a, (0, 64, 0), &["cow"], false, 1, &anywhere).map(|x| x.id), Some(10), "herd of 3 at 4 blocks vs a loner at 4");
    a[0].at = (0, 64, 1);
    assert_eq!(choose(&a, (0, 64, 0), &["cow"], false, 1, &anywhere).map(|x| x.id), Some(1), "a loner next to the bot is not passed by");
}

#[test]
fn the_bot_closes_in_to_two_and_a_half_blocks_before_it_swings() {
    use super::hunt::{near_enough, CLOSE};
    assert_eq!(CLOSE, 2.5);
    assert!(near_enough((0, 64, 0), (2, 64, 1)));
    assert!(!near_enough((0, 64, 0), (2, 64, 2)), "2.83 diagonal is too far");
    assert!(!near_enough((0, 64, 0), (3, 64, 0)));
    assert!(!near_enough((0, 64, 0), (1, 66, 0)));
}

/// `n` animals of one species in a row, the breeding pair (two) left alone.
fn only(species: &'static str, n: i32) -> Mock {
    let mut mock = Mock::new(pasture);
    mock.animals = (0..n).map(|i| MockAnimal::new(i + 1, species, (-8 + i, 64, 4))).collect();
    // a furnace and its fuel: the meat got is cooked (the mock has no trees to make one)
    mock.inv.add("furnace", 1, None);
    mock.inv.add("coal", 4, None);
    mock
}

fn meat_held<B: Body>(r: &Run<B>) -> u32 {
    const KINDS: [&str; 10] = [
        "cooked_beef", "cooked_porkchop", "cooked_mutton", "cooked_chicken", "cooked_rabbit",
        "beef", "porkchop", "mutton", "chicken", "rabbit",
    ];
    KINDS.iter().map(|k| r.body.count(k)).sum()
}

#[test]
fn a_meat_want_is_met_by_pigs_alone() {
    let mut r = run(only("pig", 4));
    assert_eq!(r.run(&want("meat", 4)), Outcome::Done);
    assert!(meat_held(&r) >= 4, "{:?}", r.body.carried().items);
}

#[test]
fn a_meat_want_is_met_by_chickens_alone() {
    let mut r = run(only("chicken", 6));
    assert_eq!(r.run(&want("meat", 4)), Outcome::Done);
    assert!(meat_held(&r) >= 4, "{:?}", r.body.carried().items);
}

#[test]
fn a_meat_want_still_takes_cows() {
    let mut mock = field(5);
    mock.inv.add("furnace", 1, None);
    mock.inv.add("coal", 4, None);
    let mut r = run(mock);
    assert_eq!(r.run(&want("meat", 4)), Outcome::Done);
    assert!(meat_held(&r) >= 4);
}

#[test]
fn a_meat_want_with_no_animal_in_reach_ends_bounded() {
    let mut mock = Mock::new(pasture);
    mock.inv.add("furnace", 1, None);
    mock.inv.add("coal", 4, None);
    let mut r = run(mock);
    let out = r.run(&want("meat", 4));
    assert!(matches!(out, Outcome::NeedsPerson(_) | Outcome::Stuck(_)), "{out:?}");
}
