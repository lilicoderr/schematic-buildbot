//! The safety rules on the mock world: healing, creepers, the way up, the drop cloud, spares.

use super::creeper::keep_away;
use super::mock::{Mock, MockAnimal};
use super::{Body, Run, State};
use crate::world::BlockPos;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

fn flat(p: BlockPos) -> &'static str {
    if p.y >= 64 { "air" } else { "stone" }
}

/// A one-wide shaft of two cells (60, 61) under rock that reaches up to y 63.
fn cave(p: BlockPos) -> &'static str {
    if p.y >= 64 || (p.x == 0 && p.z == 0 && (60..=61).contains(&p.y)) { "air" } else { "stone" }
}

fn run(mock: Mock) -> Run<Mock> {
    Run::new(mock, State::default())
}

fn logged(r: &mut Run<Mock>) -> Rc<RefCell<Vec<String>>> {
    let lines = Rc::new(RefCell::new(Vec::new()));
    let sink = lines.clone();
    r.log = Box::new(move |l| sink.borrow_mut().push(l.to_string()));
    lines
}

fn want(item: &str, n: u32) -> BTreeMap<String, u32> {
    BTreeMap::from([(item.to_string(), n)])
}

#[test]
fn a_hurt_bot_eats_seals_a_niche_and_rests_until_it_regenerates() {
    let mut mock = Mock::new(flat);
    (mock.health, mock.hunger, mock.meals) = (8.0, 12, 3);
    mock.inv.add("cobblestone", 20, None);
    let mut r = run(mock);
    r.mind_health().unwrap();
    assert!(!r.hurt && r.body.health >= 16.0 && r.body.hunger >= 18);
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for dy in 0..2 {
            assert_eq!(r.body.get(BlockPos::new(dx, 64 + dy, dz)), "cobblestone", "side {dx},{dz} at {dy}");
        }
    }
}

#[test]
fn a_hurt_bot_without_food_does_not_wait_and_hunts_first() {
    let mut mock = Mock::new(flat);
    (mock.health, mock.hunger) = (8.0, 15);
    mock.animals = (0..4).map(|i| MockAnimal::new(i + 1, "cow", (6 + i, 64, 4))).collect();
    let mut r = run(mock);
    r.mind_health().unwrap();
    assert!(r.hurt && r.body.health == 8.0, "no resting without food");
    assert!(r.food_first().is_some(), "hurt, thin food bar, cows in sight: food is the top task");
    r.hurt = false;
    assert!(r.food_first().is_none(), "healthy at food 15");
}

#[test]
fn nothing_goes_down_or_into_caves_below_fourteen_health() {
    let mut mock = Mock::new(flat);
    mock.health = 13.0;
    let mut r = run(mock);
    let mut explorer = super::explore::Explorer::default();
    assert!(r.explore_underground(&mut explorer, 16).is_err());
    assert_eq!(r.body.dug, 0);
}

#[test]
fn creepers_are_met_by_going_back_the_way_the_bot_came() {
    let mut mock = Mock::new(flat);
    mock.creepers = vec![(4, 64, 0)];
    let (mut trail, mut sealed) = (vec![(-3, 64, 0), (-2, 64, 0), (-1, 64, 0), (0, 64, 0)], None);
    assert!(keep_away(&mut mock, &mut trail, &mut sealed).unwrap());
    assert!(mock.feet.0 <= -2, "backed off to {:?}", mock.feet);
}

#[test]
fn without_a_way_back_a_block_goes_between() {
    let mut mock = Mock::new(flat);
    mock.creepers = vec![(4, 64, 0)];
    mock.inv.add("cobblestone", 3, None);
    let (mut trail, mut sealed) = (vec![], None);
    assert!(keep_away(&mut mock, &mut trail, &mut sealed).unwrap());
    assert_eq!(mock.get(BlockPos::new(1, 64, 0)), "cobblestone");
    assert!(!keep_away(&mut mock, &mut trail, &mut sealed).unwrap(), "walled once at this spot");
}

#[test]
fn a_bow_or_good_armor_leaves_the_creeper_to_the_fight_code() {
    let mut mock = Mock::new(flat);
    mock.creepers = vec![(4, 64, 0)];
    mock.armor = 10;
    let (mut trail, mut sealed) = (vec![(-1, 64, 0), (0, 64, 0)], None);
    assert!(!keep_away(&mut mock, &mut trail, &mut sealed).unwrap());
    assert_eq!(mock.feet, (0, 64, 0));
    mock.armor = 0;
    mock.health = 10.0;
    mock.inv.add("shield", 1, None);
    assert!(keep_away(&mut mock, &mut trail, &mut sealed).unwrap(), "a shield does not help at low health");
}

#[test]
fn from_a_cave_the_bot_digs_a_staircase_up_and_gathering_wood_goes_there_first() {
    let mut mock = Mock::new(cave);
    mock.feet = (0, 60, 0);
    let mut r = run(mock);
    assert!(r.underground());
    r.surface_first().unwrap();
    assert!(!r.underground() && r.body.feet.1 >= 62, "ended at {:?}", r.body.feet);
}

#[test]
fn the_drop_cloud_below_the_death_place_is_swept() {
    let mut mock = Mock::new(flat);
    mock.feet = (0, 64, 0);
    mock.drops = vec![(BlockPos::new(0, 62, 0), "cobblestone"), (BlockPos::new(2, 64, 1), "dirt"), (BlockPos::new(-3, 63, 2), "dirt")];
    let mut r = run(mock);
    let got = r.sweep_drops((0, 64, 0), 0, &|| false).unwrap();
    assert_eq!(got, 3);
    assert!(r.body.drops.is_empty());
}

#[test]
fn a_recovery_counts_only_when_items_are_in_the_bag() {
    let mut mock = Mock::new(flat);
    mock.feet = (20, 64, 20);
    mock.spill = Some((0, -2, 0));
    mock.inv.add("cobblestone", 5, None);
    mock.inv.add("dirt", 3, None);
    let mut r = run(mock);
    let lines = logged(&mut r);
    r.recover().unwrap();
    assert_eq!(super::care_run::held(&r.body.carried()), 8);
    assert!(lines.borrow().iter().any(|l| l.contains("8 items recovered")));

    let mut lost = Mock::new(flat);
    lost.feet = (20, 64, 20);
    lost.inv.add("cobblestone", 5, None);
    let mut r = run(lost);
    let lines = logged(&mut r);
    r.recover().unwrap();
    assert!(lines.borrow().iter().any(|l| l.contains("empty-handed")));
}

#[test]
fn a_death_in_the_nether_is_not_fetched_at_its_coordinates_in_the_overworld() {
    use crate::survival::nether::dimension::Dim;
    let mut mock = Mock::new(flat);
    mock.feet = (20, 64, 20);
    mock.dim = Some(Dim::Nether);
    mock.spill = Some((0, -2, 0));
    mock.inv.add("cobblestone", 5, None);
    let mut r = run(mock);
    let log = logged(&mut r);
    r.recover().unwrap();
    let lines = log.borrow();
    assert!(!lines.iter().any(|l| l.contains("items recovered") || l.contains("empty-handed")), "no walk to the Nether coordinates: {lines:?}");
    assert!(lines.iter().any(|l| l.contains("not going back")), "a clear line says why: {lines:?}");
    assert_eq!(r.body.dimension(), Some(Dim::Overworld), "the respawn is in the Overworld");
    assert_eq!(r.state.death, None, "the record is done with, the re-gear goes on");
}

#[test]
fn a_spare_stone_pickaxe_is_planned_before_the_last_one_wears_out() {
    let has = |r: &Run<Mock>| r.current_plan(&want("stick", 1)).tasks.iter().any(|t| t.action.output().0 == "stone_pickaxe");
    let mut worn = Mock::new(flat);
    worn.inv.add("stone_pickaxe", 1, Some(10));
    assert!(has(&run(worn)), "the only pickaxe is nearly spent");
    let mut whole = Mock::new(flat);
    whole.inv.add("stone_pickaxe", 1, None);
    assert!(!has(&run(whole)), "one whole pickaxe and no spare materials: nothing extra is asked");
    let mut rich = Mock::new(flat);
    rich.inv.add("stone_pickaxe", 1, None);
    rich.inv.add("cobblestone", 40, None);
    rich.inv.add("stick", 2, None);
    assert!(has(&run(rich)), "plenty of material: a spare is made");
}
