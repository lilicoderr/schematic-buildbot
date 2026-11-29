//! The tech path from nothing to diamond gear, checked against vanilla 1.21.1 recipes and by
//! executing the plans on a virtual inventory (`replay`).

use super::data::{Data, RecipeKind};
use super::replay::replay;
use super::time::{estimate, SMELT_SECS};
use super::*;

fn want(list: &[(&str, u32)]) -> BTreeMap<String, u32> {
    list.iter().map(|(i, n)| (i.to_string(), *n)).collect()
}

fn run(wanted: &[(&str, u32)], have: &Inventory, o: Options) -> SurvivalPlan {
    let wanted = want(wanted);
    let p = plan_with(&wanted, have, o);
    let world = replay(&p, have).unwrap_or_else(|e| panic!("{wanted:?}: {e}\n{}", report::render(&p)));
    assert!(p.unobtainable.is_empty(), "{:?}", p.unobtainable);
    for (item, &n) in &wanted {
        assert!(world.count(item) >= n, "{item}: {} of {n}\n{}", world.count(item), report::render(&p));
    }
    p
}

/// A vanilla recipe: result x count, grid size, pattern rows (None: shapeless), ingredients.
fn vanilla(item: &str, count: u32, grid: u8, pattern: Option<&str>, parts: &[(&str, u32)]) {
    let found = Data::get().recipes.get(item).into_iter().flatten().any(|r| {
        r.count == count
            && r.kind == RecipeKind::Craft { grid }
            && r.pattern == pattern
            && r.ingredients.len() == parts.len()
            && r.ingredients.iter().zip(parts).all(|(i, (n, c))| i.count == *c && i.options.contains(n))
    });
    assert!(found, "no vanilla recipe for {count} {item}: {:?}", Data::get().recipes.get(item));
}

#[test]
fn wood_and_stone_recipes_are_vanilla() {
    vanilla("oak_planks", 4, 2, None, &[("oak_log", 1)]);
    vanilla("stick", 4, 2, Some("0/0"), &[("oak_planks", 2)]);
    vanilla("crafting_table", 1, 2, Some("00/00"), &[("oak_planks", 4)]);
    vanilla("wooden_pickaxe", 1, 3, Some("000/.1./.1."), &[("oak_planks", 3), ("stick", 2)]);
    vanilla("wooden_axe", 1, 3, Some("00/01/.1"), &[("oak_planks", 3), ("stick", 2)]);
    vanilla("stone_pickaxe", 1, 3, Some("000/.1./.1."), &[("cobblestone", 3), ("stick", 2)]);
    vanilla("stone_sword", 1, 3, Some("0/0/1"), &[("cobblestone", 2), ("stick", 1)]);
    vanilla("furnace", 1, 3, Some("000/0.0/000"), &[("cobblestone", 8)]);
    vanilla("torch", 4, 2, Some("0/1"), &[("coal", 1), ("stick", 1)]);
    vanilla("torch", 4, 2, Some("0/1"), &[("charcoal", 1), ("stick", 1)]);
}

#[test]
fn iron_and_diamond_recipes_are_vanilla() {
    let (i, d, s) = ("iron_ingot", "diamond", "stick");
    vanilla("iron_pickaxe", 1, 3, Some("000/.1./.1."), &[(i, 3), (s, 2)]);
    vanilla("iron_sword", 1, 3, Some("0/0/1"), &[(i, 2), (s, 1)]);
    vanilla("iron_axe", 1, 3, Some("00/01/.1"), &[(i, 3), (s, 2)]);
    vanilla("iron_shovel", 1, 3, Some("0/1/1"), &[(i, 1), (s, 2)]);
    vanilla("iron_helmet", 1, 3, Some("000/0.0"), &[(i, 5)]);
    vanilla("iron_chestplate", 1, 3, Some("0.0/000/000"), &[(i, 8)]);
    vanilla("iron_leggings", 1, 3, Some("000/0.0/0.0"), &[(i, 7)]);
    vanilla("iron_boots", 1, 3, Some("0.0/0.0"), &[(i, 4)]);
    vanilla("shield", 1, 3, Some("010/000/.0."), &[("oak_planks", 6), (i, 1)]);
    vanilla("bucket", 1, 3, Some("0.0/.0."), &[(i, 3)]);
    vanilla("shears", 1, 2, Some(".0/0."), &[(i, 2)]);
    vanilla("diamond_pickaxe", 1, 3, Some("000/.1./.1."), &[(d, 3), (s, 2)]);
    vanilla("diamond_sword", 1, 3, Some("0/0/1"), &[(d, 2), (s, 1)]);
    vanilla("diamond_chestplate", 1, 3, Some("0.0/000/000"), &[(d, 8)]);
    vanilla("bow", 1, 3, Some(".01/0.1/.01"), &[(s, 3), ("string", 3)]);
    vanilla("arrow", 4, 3, Some("0/1/2"), &[("flint", 1), (s, 1), ("feather", 1)]);
    vanilla("white_bed", 1, 3, Some("000/111"), &[("white_wool", 3), ("oak_planks", 3)]);
}

#[test]
fn smelting_and_fuel_facts() {
    let data = Data::get();
    let smelts = |out: &str, input: &str| {
        data.recipes[out].iter().any(|r| r.kind == RecipeKind::Smelt { ticks: 200 } && r.ingredients[0].options.contains(&input))
    };
    assert!(smelts("iron_ingot", "raw_iron") && smelts("charcoal", "oak_log") && smelts("charcoal", "birch_log"));
    assert_eq!((data.fuels["coal"], data.fuels["charcoal"], data.fuels["oak_log"], data.fuels["oak_planks"]), (1600, 1600, 300, 300));
}

fn deps_of(p: &SurvivalPlan, id: usize, out: &mut Vec<usize>) {
    for &d in &p.tasks[id].deps {
        if !out.contains(&d) {
            out.push(d);
            deps_of(p, d, out);
        }
    }
}

/// Every task that digs with a required tool comes after the task that makes that tool.
fn assert_tools_first(p: &SurvivalPlan) {
    for t in &p.tasks {
        let Action::Gather { tool: Some(tool), .. } = &t.action else { continue };
        if !tool.required {
            continue;
        }
        let mut all = Vec::new();
        deps_of(p, t.id, &mut all);
        let made = all.iter().any(|&d| p.tasks[d].action.output().0 == tool.item);
        assert!(made, "{:?} before its {}\n{}", t.action, tool.item, report::render(p));
    }
}

const IRON_KIT: [(&str, u32); 10] = [
    ("iron_pickaxe", 1),
    ("iron_sword", 1),
    ("iron_axe", 1),
    ("iron_shovel", 1),
    ("iron_helmet", 1),
    ("iron_chestplate", 1),
    ("iron_leggings", 1),
    ("iron_boots", 1),
    ("shield", 1),
    ("bucket", 1),
];

fn smelts(p: &SurvivalPlan) -> Vec<(String, u32, u32)> {
    let one = |t: &Task| match &t.action {
        Action::Smelt { item, count, fuel_count, .. } => Some((item.clone(), *count, *fuel_count)),
        _ => None,
    };
    p.tasks.iter().filter_map(one).collect()
}

fn crafts(p: &SurvivalPlan, item: &str) -> usize {
    p.tasks.iter().filter(|t| matches!(&t.action, Action::Craft { item: i, .. } if i == item)).count()
}

#[test]
fn empty_inventory_reaches_full_iron_gear() {
    let p = run(&IRON_KIT, &Inventory::default(), Options::default());
    assert!(p.tasks.len() <= 45, "{} steps\n{}", p.tasks.len(), report::render(&p));
    assert!(p.tasks.iter().all(|t| !matches!(t.action, Action::Manual { .. })), "{}", report::render(&p));
    assert_tools_first(&p);
    // 3+2+3+1 tools, 5+8+7+4 armor, shield 1, bucket 3 = 37 ingots, smelted in one batch;
    // 5 coal burn 8000 ticks for the 7400 needed
    assert_eq!(smelts(&p), vec![("iron_ingot".to_string(), 37, 5)]);
    assert_eq!((crafts(&p, "stick"), crafts(&p, "crafting_table"), crafts(&p, "furnace")), (1, 1, 1));
    // coal is gathered for the merged batch only, not once per unmerged smelt
    let coal: u32 = p.tasks.iter().filter_map(|t| match &t.action {
        Action::Gather { item, count, .. } if item == "coal" => Some(*count),
        _ => None,
    }).sum();
    assert_eq!(coal, 5, "{}", report::render(&p));
    assert!(!p.leftovers.contains_key("coal"), "{:?}", p.leftovers);
    let e = estimate(&p);
    assert!(e.smelt >= 37.0 * SMELT_SECS && e.total < 1800.0, "{e:?}");
}

#[test]
fn iron_is_never_mined_before_a_stone_pickaxe() {
    let p = run(&[("iron_ingot", 3)], &Inventory::default(), Options::default());
    assert_tools_first(&p);
    let at = |kind: &str, item: &str| {
        p.tasks.iter().position(|t| t.action.output().0 == item && format!("{:?}", t.action).starts_with(kind)).unwrap()
    };
    assert!(at("Craft", "stone_pickaxe") < at("Gather", "raw_iron"));
    assert!(at("Craft", "wooden_pickaxe") < at("Gather", "cobblestone"));
}

#[test]
fn diamond_tools_wait_for_an_iron_pickaxe() {
    let p = run(&[("diamond_pickaxe", 1), ("diamond_sword", 1)], &Inventory::default(), Options::default());
    assert_tools_first(&p);
    assert_eq!(crafts(&p, "iron_pickaxe"), 1, "{}", report::render(&p));
    assert!(p.tasks.len() <= 40, "{}", report::render(&p));
}

#[test]
fn held_items_and_stations_are_reused() {
    let have = Inventory::parse("iron_ingot 37\ncrafting_table 1\nstick 20\noak_planks 6").unwrap();
    let p = run(&IRON_KIT, &have, Options::default());
    assert!(p.tasks.iter().all(|t| matches!(t.action, Action::Craft { .. })), "only crafting is left\n{}", report::render(&p));
    assert_eq!(crafts(&p, "crafting_table"), 0);
    assert_eq!(p.from_inventory.get("iron_ingot"), Some(&37));
}

#[test]
fn bow_arrows_torches_and_bed() {
    let kit = [("bow", 1), ("arrow", 16), ("torch", 16), ("white_bed", 1)];
    let p = run(&kit, &Inventory::default(), Options::default());
    assert_tools_first(&p);
    for item in ["feather", "white_wool"] {
        let ok = p.tasks.iter().any(|t| matches!(&t.action, Action::Hunt { item: i, hostile: false, .. } if i == item));
        assert!(ok, "{item} comes from animals
{}", report::render(&p));
    }
    // string: a cobweb with shears, or a spider; either way not left to a person
    assert!(!p.tasks.iter().any(|t| matches!(t.action, Action::Manual { .. })), "{}", report::render(&p));
    assert!(p.tasks.iter().any(|t| matches!(&t.action, Action::Gather { item, .. } if item == "flint")));
    assert!(p.tasks.len() <= 40, "{}", report::render(&p));
}

#[test]
fn without_coal_logs_are_the_fuel_and_torches_use_charcoal() {
    let o = Options { no_coal: true, ..Options::default() };
    let p = run(&[("iron_ingot", 8), ("torch", 8)], &Inventory::default(), o);
    let coal = |t: &Task| matches!(&t.action, Action::Gather { item, .. } if item == "coal");
    assert!(!p.tasks.iter().any(coal), "{}", report::render(&p));
    let charcoal = p.tasks.iter().any(|t| matches!(&t.action, Action::Smelt { item, fuel, .. } if item == "charcoal" && fuel.ends_with("_log")));
    assert!(charcoal, "{}", report::render(&p));
    let iron = p.tasks.iter().find_map(|t| match &t.action {
        Action::Smelt { item, fuel, fuel_count, .. } if item == "iron_ingot" => Some((fuel.clone(), *fuel_count)),
        _ => None,
    });
    assert_eq!(iron, Some(("oak_log".to_string(), 6)), "8 x 200 ticks over 300 per log");
}
