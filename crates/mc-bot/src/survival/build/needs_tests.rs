use super::*;
use crate::schematic::Schematic;
use crate::slice::slice;

fn plan_of(text: &str) -> Plan {
    slice(&Schematic::parse(text).unwrap(), (2, 64, 2), 767).unwrap()
}

fn known(i: &str) -> bool {
    crate::version::DEFAULT.tables.item_id(i).is_some()
}

#[test]
fn the_blueprint_items_are_exact() {
    let text = include_str!("../../../../../blueprints/stair-tower.txt");
    let schem = Schematic::parse(text).unwrap();
    let n = needs(&plan_of(text), &known);
    assert!(n.unsupported.is_empty(), "{:?}", n.unsupported);
    let total: u32 = n.blocks.values().sum();
    // every block costs one item, a double slab two
    let double = schem.blocks.iter().filter(|b| b.prop("type") == Some("double")).count();
    assert_eq!(total as usize, schem.blocks.len() + double);
    assert!(n.scaffold_peak <= n.scaffold_total);
}

#[test]
fn missing_lists_everything_including_scaffold() {
    let n = Needs { blocks: [("glass".into(), 4), ("dirt".into(), 2)].into(), scaffold_total: 20, scaffold_peak: 5, ..Default::default() };
    assert_eq!(n.scaffold_required(), 13);
    let short = check(&n, &[("glass".to_string(), 1)].into(), None).unwrap_err();
    assert_eq!(short, [
        Shortfall { item: "dirt".into(), need: 15, have: 0 },
        Shortfall { item: "glass".into(), need: 4, have: 1 },
    ]);
    // dirt for the blueprint is not counted twice as scaffold
    let stock: Stock = [("glass".into(), 4), ("dirt".into(), 14)].into();
    assert!(check(&n, &stock, None).is_err());
    let stock: Stock = [("glass".into(), 4), ("dirt".into(), 15)].into();
    assert_eq!(check(&n, &stock, None).unwrap(), "dirt");
}

#[test]
fn cobblestone_scaffold_needs_a_pickaxe() {
    let n = Needs { scaffold_total: 3, scaffold_peak: 3, ..Default::default() };
    let mut stock: Stock = [("cobblestone".into(), 64)].into();
    assert!(check(&n, &stock, None).is_err());
    assert!(check(&n, &stock, Some("cobblestone")).unwrap_err()[0].item.starts_with("pickaxe"));
    stock.insert("wooden_pickaxe".into(), 1);
    assert_eq!(check(&n, &stock, None).unwrap(), "cobblestone");
}

#[test]
fn the_carry_list_follows_plan_order_and_fits() {
    let plan = plan_of("palette S stone\npalette G glass\nlayer 0\nSSS\nlayer 1\nGGG\n");
    let all = carry_list(&plan, 0, "dirt", 0, 36);
    assert_eq!(all, [("stone".to_string(), 3), ("glass".to_string(), 3)]);
    assert_eq!(carry_list(&plan, 0, "dirt", 8, 2), [("dirt".to_string(), 8), ("stone".to_string(), 3)]);
}
