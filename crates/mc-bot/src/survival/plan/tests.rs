use super::catalog::{Catalog, Method};
use super::data::Data;
use super::replay::replay;
use super::*;

fn want(list: &[(&str, u32)]) -> BTreeMap<String, u32> {
    list.iter().map(|(i, n)| (i.to_string(), *n)).collect()
}

/// Plans and executes; every wanted item must be there at the end.
fn run(wanted: &BTreeMap<String, u32>, have: &Inventory) -> SurvivalPlan {
    let p = plan(wanted, have);
    let world = replay(&p, have).unwrap_or_else(|e| panic!("{wanted:?}: {e}\n{}", report::render(&p)));
    for (item, &n) in wanted {
        if !p.unobtainable.iter().any(|b| &b.item == item) {
            assert!(world.count(item) >= n, "{item}: {} of {n}\n{}", world.count(item), report::render(&p));
        }
    }
    p
}

fn position(p: &SurvivalPlan, kind: &str, item: &str) -> usize {
    p.tasks
        .iter()
        .position(|t| {
            let k = match t.action {
                Action::Gather { .. } => "gather",
                Action::Craft { .. } => "craft",
                Action::Smelt { .. } => "smelt",
                Action::Smith { .. } => "smith",
                Action::Hunt { .. } => "hunt",
                Action::Manual { .. } => "manual",
            };
            k == kind && t.action.output().0 == item
        })
        .unwrap_or_else(|| panic!("no {kind} {item}\n{}", report::render(p)))
}

#[test]
fn iron_pickaxe_from_nothing() {
    let p = run(&want(&[("iron_pickaxe", 1)]), &Inventory::default());
    let order = [
        ("gather", "oak_log"),
        ("craft", "oak_planks"),
        ("craft", "wooden_pickaxe"),
        ("gather", "cobblestone"),
        ("craft", "stone_pickaxe"),
        ("gather", "raw_iron"),
        ("smelt", "iron_ingot"),
        ("craft", "iron_pickaxe"),
    ];
    let at: Vec<usize> = order.iter().map(|(k, i)| position(&p, k, i)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}\n{}", report::render(&p));
    for once in ["crafting_table", "furnace", "wooden_pickaxe", "stone_pickaxe"] {
        assert_eq!(p.tasks.iter().filter(|t| t.action.output() == (once, 1)).count(), 1, "{once}");
    }
    assert!(position(&p, "craft", "furnace") < position(&p, "smelt", "iron_ingot"));
    assert!(!p.tasks.iter().any(|t| matches!(t.action, Action::Manual { .. })));
}

#[test]
fn every_item_alone_gives_an_executable_plan() {
    let mut manual = 0;
    for &item in Data::get().items.keys().filter(|i| **i != "air") {
        for n in [1, 37] {
            let p = run(&want(&[(item, n)]), &Inventory::default());
            if p.tasks.iter().any(|t| matches!(&t.action, Action::Manual { hint, .. } if hint.contains("circular"))) {
                println!("cycle for {n} {item}:
{}", report::render(&p));
                manual += 1;
            }
        }
    }
    assert_eq!(manual, 0, "a plan ran into a requirement cycle");
}

#[test]
fn everything_at_once_is_executable_and_deterministic() {
    let all: BTreeMap<String, u32> =
        Data::get().items.keys().filter(|i| **i != "air" && Data::get().durability(i) == 0).map(|i| (i.to_string(), 3)).collect();
    let p = run(&all, &Inventory::default());
    assert_eq!(p, plan(&all, &Inventory::default()));
}

#[test]
fn chosen_methods_never_form_a_cycle() {
    fn walk(item: &str, path: &mut Vec<String>) {
        assert!(!path.iter().any(|p| p == item), "cycle {path:?} {item}");
        assert!(path.len() < 40, "{path:?}");
        path.push(item.into());
        let catalog = Catalog::get();
        match catalog.method(item) {
            Some(Method::Make(r)) => r.ingredients.iter().for_each(|i| walk(catalog.cheapest(&i.options, &[]).unwrap(), path)),
            Some(Method::Manual(rule)) => rule.inputs.iter().for_each(|(i, _)| walk(i, path)),
            _ => {}
        }
        path.pop();
    }
    Data::get().items.keys().for_each(|i| walk(i, &mut Vec::new()));
}

#[test]
fn compression_recipes_use_what_is_held() {
    let mut have = Inventory::default();
    have.add("iron_block", 2, None);
    let p = run(&want(&[("iron_nugget", 30), ("iron_ingot", 9)]), &have);
    assert!(p.tasks.iter().all(|t| matches!(t.action, Action::Craft { .. })), "{}", report::render(&p));
    // A wanted material that is already held is not turned into something else.
    let mut have = Inventory::default();
    have.add("iron_block", 1, None);
    let p = run(&want(&[("iron_block", 1), ("iron_ingot", 1)]), &have);
    assert!(position(&p, "gather", "raw_iron") > 0);
}

#[test]
fn inventory_shortens_the_plan_and_worn_tools_get_replaced() {
    let have = Inventory::parse("iron_pickaxe 1\nfurnace 1\ncoal 10\nraw_iron 3").unwrap();
    let p = run(&want(&[("iron_ingot", 3)]), &have);
    assert_eq!(p.tasks.len(), 1, "{}", report::render(&p));
    assert!(matches!(&p.tasks[0].action, Action::Smelt { fuel, fuel_count: 1, .. } if fuel == "coal"));
    let worn = Inventory::parse("stone_pickaxe 1 @5").unwrap();
    let p = run(&want(&[("cobblestone", 300)]), &worn);
    assert_eq!(p.tasks.iter().filter(|t| t.action.output().0 == "stone_pickaxe").map(|t| t.action.output().1).sum::<u32>(), 3);
}

#[test]
fn nether_manual_and_creative_items_are_reported() {
    let p = run(&want(&[("quartz_block", 2), ("ender_pearl", 2), ("bedrock", 4), ("stripped_oak_log", 2), ("netherite_block", 1)]), &Inventory::default());
    assert!(p.tasks.iter().any(|t| matches!(&t.action, Action::Gather { item, dimension: Dimension::Nether, .. } if item == "quartz")));
    assert!(p.tasks.iter().any(|t| matches!(&t.action, Action::Manual { reason: ManualReason::MobDrop, .. })));
    let strip = &p.tasks[position(&p, "manual", "stripped_oak_log")];
    assert!(!strip.deps.is_empty(), "the log is gathered before it is stripped");
    assert_eq!(p.unobtainable.len(), 1);
    assert_eq!((p.unobtainable[0].item.as_str(), p.unobtainable[0].count), ("bedrock", 4));
    let text = report::render(&p);
    assert!(text.contains("Nether") && text.contains("bedrock"), "{text}");
}

#[test]
fn random_drops_estimate_the_blocks_to_break() {
    let p = run(&want(&[("flint", 10)]), &Inventory::default());
    let Action::Gather { breaks, random_drop, .. } = p.tasks[position(&p, "gather", "flint")].action else { unreachable!() };
    assert!(random_drop && breaks == 100, "{breaks}");
}

#[test]
fn factory_small_plans_and_reports() {
    let bytes = include_bytes!("../../../../../blueprints/factory-small.schem");
    let schematic = crate::schem::parse(bytes, "factory-small.schem").unwrap();
    let wanted = wanted_for(&schematic);
    let p = run(&wanted, &Inventory::default());
    assert!(p.tasks.len() > 20);
    assert_eq!(p, plan(&wanted, &Inventory::default()));
    let text = report::render(&p);
    assert!(text.contains("craft "), "{text}");
    println!("{text}");
}

#[test]
fn a_held_diamond_pickaxe_is_not_crafted_again_for_obsidian() {
    // live stage 2: with a diamond pickaxe in hand the bot still planned iron_pickaxe + 3 diamonds
    let have = Inventory::parse("diamond_pickaxe 1\nbucket 1\nwater_bucket 1\nlava_bucket 1").unwrap();
    let p = run(&want(&[("diamond_pickaxe", 1), ("obsidian", 10)]), &have);
    let text = report::render(&p);
    assert_eq!(p.tasks.len(), 1, "{text}");
}
