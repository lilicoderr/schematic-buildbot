use super::catalog::{Catalog, Method};
use super::reserve::{with_reserve, Reserve};
use super::replay::replay;
use super::time::estimate;
use super::*;

fn want(list: &[(&str, u32)]) -> BTreeMap<String, u32> {
    list.iter().map(|(i, n)| (i.to_string(), *n)).collect()
}

fn hunts(p: &SurvivalPlan) -> Vec<(&str, u32, bool, &[String])> {
    p.tasks
        .iter()
        .filter_map(|t| match &t.action {
            Action::Hunt { item, count, hostile, mobs, .. } => Some((item.as_str(), *count, *hostile, mobs.as_slice())),
            _ => None,
        })
        .collect()
}

#[test]
fn passive_drops_are_hunted_not_left_to_a_person() {
    for (item, mob) in [
        ("beef", "cow"), ("leather", "cow"), ("porkchop", "pig"), ("chicken", "chicken"), ("feather", "chicken"),
        ("mutton", "sheep"), ("white_wool", "sheep"), ("rabbit", "rabbit"),
    ] {
        let p = plan(&want(&[(item, 3)]), &Inventory::default());
        assert!(p.unobtainable.is_empty() && p.tasks.len() == 1, "{item}");
        let h = hunts(&p);
        assert_eq!(h.len(), 1, "{item}: {:?}", p.tasks);
        assert!(h[0].1 >= 3 && !h[0].2 && h[0].3.iter().any(|m| m == mob), "{item}: {h:?}");
    }
}

#[test]
fn monster_drops_are_hunted_but_marked_hostile() {
    for (item, mob) in [("bone", "skeleton"), ("gunpowder", "creeper"), ("rotten_flesh", "zombie"), ("spider_eye", "spider")] {
        let p = plan(&want(&[(item, 2)]), &Inventory::default());
        let h = hunts(&p);
        assert_eq!(h.len(), 1, "{item}: {:?}", p.tasks);
        assert!(h[0].2 && h[0].3.iter().any(|m| m == mob), "{item}: {h:?}");
    }
}

#[test]
fn passive_animals_are_preferred_and_monsters_cost_more() {
    let c = Catalog::get();
    assert!(matches!(c.method("beef"), Some(Method::Hunt(s)) if !s.hostile));
    assert!(c.cost("beef") < c.cost("bone") && c.cost("beef") < c.cost("gunpowder"));
    // items nothing hunts stay for a person
    assert!(matches!(c.method("ender_pearl"), Some(Method::Manual(_))));
}

#[test]
fn twelve_cooked_beef_means_kills_and_a_furnace() {
    let p = plan(&want(&[("cooked_beef", 12)]), &Inventory::default());
    assert!(p.tasks.iter().all(|t| !matches!(t.action, Action::Manual { .. })), "{}", report::render(&p));
    let Some(Action::Hunt { kills, count, .. }) = p.tasks.iter().map(|t| &t.action).find(|a| matches!(a, Action::Hunt { .. })) else {
        panic!("no hunt")
    };
    assert!(*count >= 12 && *kills >= 6, "{count} beef from {kills} kills");
    assert!(p.tasks.iter().any(|t| matches!(&t.action, Action::Smelt { item, .. } if item == "cooked_beef")));
    replay(&p, &Inventory::default()).unwrap();
    assert!(estimate(&p).gather > 100.0, "kills take time");
}

#[test]
fn the_default_reserve_is_fully_obtainable_with_a_bow() {
    let have = Inventory::parse("bow 1").unwrap();
    let wanted = with_reserve(&want(&[("stone_pickaxe", 1)]), &have, Reserve::default());
    let p = plan(&wanted, &have);
    assert!(p.unobtainable.is_empty());
    assert!(p.tasks.iter().all(|t| !matches!(t.action, Action::Manual { .. })), "{}", report::render(&p));
    let h = hunts(&p);
    assert!(h.iter().any(|x| x.0 == "feather") && h.iter().any(|x| x.0 == "beef"), "{h:?}");
    assert!(h.iter().all(|x| !x.2), "arrows and food need no monster");
    replay(&p, &have).unwrap();
}

#[test]
fn other_cooked_food_counts_toward_the_food_reserve() {
    let have = Inventory::parse("cooked_porkchop 5\nbread 3").unwrap();
    let w = with_reserve(&want(&[("stone_pickaxe", 1)]), &have, Reserve::default());
    assert_eq!(w["cooked_beef"], 4);
    let full = Inventory::parse("cooked_porkchop 12").unwrap();
    assert!(!with_reserve(&BTreeMap::new(), &full, Reserve::default()).contains_key("cooked_beef"));
}


const PASSIVE_MEAT: [&str; 5] = ["cow", "pig", "sheep", "chicken", "rabbit"];

#[test]
fn a_meat_want_is_met_by_any_cooked_meat_held() {
    let have = Inventory::parse("cooked_porkchop 4").unwrap();
    let p = plan(&want(&[("meat", 4)]), &have);
    assert!(p.tasks.is_empty() && p.unobtainable.is_empty(), "{}", report::render(&p));
}

#[test]
fn a_meat_want_hunts_any_passive_animal_and_cooks_the_meat_got() {
    let have = Inventory::default();
    let p = plan(&want(&[("meat", 6)]), &have);
    assert!(p.unobtainable.is_empty() && p.tasks.iter().all(|t| !matches!(t.action, Action::Manual { .. })), "{}", report::render(&p));
    let h = hunts(&p);
    assert_eq!(h.len(), 1, "{}", report::render(&p));
    assert!(h[0].1 >= 6 && !h[0].2, "{h:?}");
    for m in PASSIVE_MEAT {
        assert!(h[0].3.iter().any(|x| x == m), "{m} is not among {:?}", h[0].3);
    }
    replay(&p, &have).unwrap();
}

#[test]
fn raw_meat_held_is_cooked_for_a_meat_want_and_not_hunted_again() {
    let have = Inventory::parse("porkchop 3\nfurnace 1\ncoal 4").unwrap();
    let p = plan(&want(&[("meat", 3)]), &have);
    assert!(hunts(&p).is_empty(), "{}", report::render(&p));
    assert!(p.tasks.iter().any(|t| matches!(&t.action, Action::Smelt { item, .. } if item == "cooked_porkchop")), "{}", report::render(&p));
    replay(&p, &have).unwrap();
}

#[test]
fn a_kind_specific_want_still_hunts_only_its_own_animal() {
    let p = plan(&want(&[("cooked_mutton", 3)]), &Inventory::default());
    let h = hunts(&p);
    assert!(!h.is_empty() && h.iter().all(|x| x.3.iter().all(|m| m == "sheep")), "{h:?}");
}
