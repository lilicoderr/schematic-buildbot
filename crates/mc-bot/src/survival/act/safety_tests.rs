use super::*;
use std::collections::HashMap;

/// Stone below y = 60, plus the given blocks; "air" elsewhere.
fn world(extra: &[((i32, i32, i32), &'static str)]) -> impl Fn(BlockPos) -> Option<&'static str> {
    let map: HashMap<(i32, i32, i32), &'static str> = extra.iter().copied().collect();
    move |p| Some(*map.get(&(p.x, p.y, p.z)).unwrap_or(if p.y < 60 { &"stone" } else { &"air" }))
}

fn hazard(w: &Names, pos: BlockPos, feet: Vec3) -> Option<String> {
    dig_hazard(w, &|p| w(p).is_some_and(|n| !matches!(n, "air" | "water" | "lava")), pos, feet)
}

const FEET: Vec3 = Vec3 { x: 0.5, y: 64.0, z: 0.5 };
const UNDER: BlockPos = BlockPos { x: 0, y: 63, z: 0 };

#[test]
fn never_a_drop_higher_than_three() {
    // a pillar from 60 to 63: removing the top block drops one
    let pillar = [((0, 60, 0), "dirt"), ((0, 61, 0), "dirt"), ((0, 62, 0), "dirt"), ((0, 63, 0), "dirt")];
    assert_eq!(hazard(&world(&pillar), UNDER, FEET), None);
    // only the top block left: four down
    assert!(hazard(&world(&pillar[3..]), UNDER, FEET).unwrap().contains("drop 4.0"));
}

#[test]
fn never_into_water_or_next_to_lava() {
    let into_water = [((0, 63, 0), "dirt"), ((0, 62, 0), "water"), ((0, 61, 0), "dirt")];
    assert!(hazard(&world(&into_water), UNDER, FEET).unwrap().contains("water"));
    let onto_lava = [((0, 63, 0), "dirt"), ((0, 62, 0), "lava"), ((0, 61, 0), "dirt")];
    assert!(hazard(&world(&onto_lava), UNDER, FEET).unwrap().contains("lava"));
    let beside = [((3, 60, 0), "stone"), ((4, 60, 0), "lava")];
    assert!(hazard(&world(&beside), BlockPos::new(3, 60, 0), Vec3::new(0.5, 60.0, 0.5)).unwrap().contains("lava"));
}

#[test]
fn never_with_gravel_over_the_head() {
    let w = world(&[((0, 66, 0), "stone"), ((0, 67, 0), "gravel")]);
    let feet = Vec3::new(0.5, 60.0, 0.5);
    assert!(hazard(&w, BlockPos::new(0, 66, 0), feet).unwrap().contains("falling"));
    assert_eq!(hazard(&w, BlockPos::new(0, 67, 0), feet), None);
}

#[test]
fn gathering_leaves_buildings_and_protected_blocks_alone() {
    let cabin = world(&[((0, 60, 0), "oak_log"), ((1, 60, 0), "oak_planks"), ((9, 60, 0), "oak_log"), ((9, 61, 0), "oak_log")]);
    let free = |_: BlockPos| false;
    assert!(gather_refusal(&cabin, &free, BlockPos::new(0, 60, 0)).unwrap().contains("building"));
    assert_eq!(gather_refusal(&cabin, &free, BlockPos::new(9, 60, 0)), None);
    assert!(gather_refusal(&cabin, &|p| p.x == 9, BlockPos::new(9, 60, 0)).unwrap().contains("protected"));
    assert!(gather_refusal(&cabin, &free, BlockPos::new(1, 60, 0)).unwrap().contains("not a natural"));
    for made in ["cobblestone", "stripped_oak_log", "glass", "crafting_table", "stone_bricks"] {
        assert!(!is_natural(made), "{made}");
    }
}

#[test]
fn gathering_does_not_drop_sand_or_open_water() {
    let w = world(&[((0, 60, 0), "stone"), ((0, 61, 0), "sand"), ((5, 60, 0), "stone"), ((6, 60, 0), "water")]);
    let free = |_: BlockPos| false;
    assert!(gather_refusal(&w, &free, BlockPos::new(0, 60, 0)).unwrap().contains("fall"));
    assert_eq!(gather_refusal(&w, &free, BlockPos::new(0, 61, 0)), None);
    assert!(gather_refusal(&w, &free, BlockPos::new(5, 60, 0)).unwrap().contains("liquid"));
}
