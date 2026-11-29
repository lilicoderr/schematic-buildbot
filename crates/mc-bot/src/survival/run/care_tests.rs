use super::*;

fn facts() -> Facts {
    Facts { health: 20.0, armor: 0, shield: false, bow: false, gap: 4.0, way_back: true, blocks: true }
}

#[test]
fn hurt_below_twelve_and_fit_only_with_food() {
    assert!(!is_hurt(false, 12.0, 5));
    assert!(is_hurt(false, 11.5, 20));
    assert!(is_hurt(true, 16.0, 17), "regeneration needs food 18");
    assert!(is_hurt(true, 15.5, 20));
    assert!(!is_hurt(true, 16.0, 18));
    assert!(may_dig_down(14.0) && !may_dig_down(13.5));
}

#[test]
fn a_bot_without_a_shield_keeps_away_from_creepers() {
    assert_eq!(creeper_plan(&facts()), Creeper::Retreat);
    assert_eq!(creeper_plan(&Facts { way_back: false, ..facts() }), Creeper::Seal);
    assert_eq!(creeper_plan(&Facts { way_back: false, blocks: false, ..facts() }), Creeper::Fight, "cornered");
    assert_eq!(creeper_plan(&Facts { gap: 12.0, ..facts() }), Creeper::Ignore);
    assert_eq!(creeper_plan(&Facts { gap: 6.5, ..facts() }), Creeper::Ignore);
}

#[test]
fn low_health_avoids_even_with_a_shield() {
    let f = Facts { shield: true, ..facts() };
    assert_eq!(creeper_plan(&f), Creeper::Fight);
    assert_eq!(creeper_plan(&Facts { health: 9.0, ..f }), Creeper::Retreat);
}

#[test]
fn a_bow_kills_from_range_and_strikes_need_armor_and_health() {
    assert_eq!(creeper_plan(&Facts { bow: true, gap: 6.0, ..facts() }), Creeper::Fight);
    assert_eq!(creeper_plan(&Facts { bow: true, gap: 3.0, ..facts() }), Creeper::Retreat, "too close to shoot");
    assert_eq!(creeper_plan(&Facts { armor: 10, ..facts() }), Creeper::Fight);
    assert_eq!(creeper_plan(&Facts { armor: 12, health: 13.0, ..facts() }), Creeper::Retreat);
    assert_eq!(creeper_plan(&Facts { armor: 9, ..facts() }), Creeper::Retreat);
}

#[test]
fn the_retreat_follows_the_trail_away_from_the_threat() {
    let trail = [(0, 64, 0), (1, 64, 0), (2, 64, 0), (3, 64, 0)];
    assert_eq!(retreat_cell(&trail, (3, 64, 0), (6, 64, 0)), Some((2, 64, 0)));
    assert_eq!(retreat_cell(&trail, (3, 64, 0), (-3, 64, 0)), None, "the way back leads to it");
    assert_eq!(retreat_cell(&trail, (9, 64, 9), (6, 64, 0)), None, "not next to the trail");
}

#[test]
fn surface_work_is_logs_sand_cane_crops() {
    assert!(surface_work(&["oak_log", "birch_log"]) && surface_work(&["sand"]) && surface_work(&["sugar_cane"]));
    assert!(!surface_work(&["stone"]) && !surface_work(&["oak_log", "iron_ore"]) && !surface_work(&[]));
}

fn rock(p: BlockPos) -> Option<&'static str> {
    Some(if p.y < 64 { "stone" } else { "air" })
}

#[test]
fn a_stair_up_breaks_three_blocks_and_never_under_gravel() {
    let dug = stair_up(&rock, (0, 60, 0), (1, 0)).expect("plain rock");
    assert_eq!(dug.len(), 3);
    let sand_above = |p: BlockPos| if p.x == 1 && p.y == 63 { Some("gravel") } else { rock(p) };
    assert!(stair_up(&sand_above, (0, 60, 0), (1, 0)).is_none());
    let wet = |p: BlockPos| if p.x == 2 && p.y == 61 { Some("water") } else { rock(p) };
    assert!(stair_up(&wet, (0, 60, 0), (1, 0)).is_none());
    let unknown = |p: BlockPos| if p.y == 62 { None } else { rock(p) };
    assert!(stair_up(&unknown, (0, 60, 0), (1, 0)).is_none());
}

#[test]
fn the_drop_cloud_is_swept_from_the_death_spot_outward() {
    let cells = sweep_cells((10, 20, 10), 4);
    assert_eq!(cells[0], (10, 20, 10));
    assert!(cells.contains(&(10, 18, 10)) && cells.contains(&(14, 21, 10)) && !cells.contains(&(10, 22, 10)));
    assert!(cells.iter().all(|c| (c.0 - 10).pow(2) + (c.2 - 10).pow(2) <= 16));
    let order: Vec<i32> = cells.iter().map(|c| (c.0 - 10).pow(2) + (c.2 - 10).pow(2) + 4 * (c.1 - 20).pow(2)).collect();
    assert!(order.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn a_spare_pickaxe_is_wanted_before_the_last_one_wears_out() {
    let mut inv = Inventory::default();
    assert!(spare_pickaxe(&inv).is_none(), "no pickaxe: the plan makes one");
    inv.add("stone_pickaxe", 1, None);
    assert_eq!(spare_pickaxe(&inv), None, "no spare materials in the bag");
    inv.add("cobblestone", 40, None);
    inv.add("stick", 2, None);
    assert_eq!(spare_pickaxe(&inv), Some(("stone_pickaxe", 2)));
    inv.add("stone_pickaxe", 1, None);
    assert_eq!(spare_pickaxe(&inv), None);
    let mut worn = Inventory::default();
    worn.add("stone_pickaxe", 1, Some(10));
    assert_eq!(spare_pickaxe(&worn), Some(("stone_pickaxe", 1)), "the only one is nearly gone");
    worn.add("stone_pickaxe", 1, None);
    assert_eq!(spare_pickaxe(&worn), None, "a whole one is there");
    assert!(worn_out("stone_pickaxe", 13) && !worn_out("stone_pickaxe", 14), "131 uses");
    let mut iron = Inventory::default();
    iron.add("iron_pickaxe", 1, None);
    iron.add("cobblestone", 40, None);
    iron.add("stick", 4, None);
    assert_eq!(spare_pickaxe(&iron), None, "iron is not cheap");
}

#[test]
fn vulnerable_depends_on_armor_and_health() {
    // (armor, health, vulnerable)
    for (a, h, v) in [
        (0, 20.0, false), (0, 17.9, true), (4, 18.0, false), (5, 17.0, false), (5, 9.9, true),
        (9, 10.0, false), (10, 9.0, false), (10, 2.9, true), (15, 2.9, true), (15, 3.0, false), (16, 2.0, false),
    ] {
        assert_eq!(vulnerable(a, h), v, "armor {a} health {h}");
    }
    assert!(may_dig_down(14.0) && !may_dig_down_armored(14.0, 0), "14 health in no armor is vulnerable");
    assert!(may_dig_down_armored(14.0, 10));
    assert!(!may_dig_down_armored(13.0, 20));
}

#[test]
fn depth_night_and_hunger_rules() {
    assert!(!may_descend_to(49, false) && may_descend_to(49, true) && may_descend_to(50, false));
    assert!(!may_go_out(true, false) && may_go_out(true, true) && may_go_out(false, false));
    assert!(eat_before_descent(55, 10) && !eat_before_descent(55, 18) && !eat_before_descent(70, 3));
}
