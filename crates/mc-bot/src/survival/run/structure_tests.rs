//! The guesses that keep natural-looking builds standing, and where digging is allowed.

use super::protect::{Area, Rules};
use super::safety::safe_to_dig;
use crate::world::BlockPos;

type Cell = (i32, i32, i32);

/// Flat grass at y 63 over stone, with `build` on top.
fn may(build: impl Fn(Cell) -> Option<&'static str>, rules: &Rules, p: Cell) -> bool {
    let view = |q: BlockPos| {
        let ground = if q.y >= 64 { "air" } else if q.y == 63 { "grass_block" } else { "stone" };
        Some(build((q.x, q.y, q.z)).unwrap_or(ground))
    };
    safe_to_dig(&view, rules, BlockPos::new(p.0, p.1, p.2))
}

/// A closed 5x5 hut with walls three high, a roof and a doorway.
fn hut(name: &'static str) -> impl Fn(Cell) -> Option<&'static str> {
    move |(x, y, z)| {
        let inside = (0..=4).contains(&x) && (0..=4).contains(&z);
        let shell = x == 0 || x == 4 || z == 0 || z == 4 || y == 67;
        let door = x == 2 && z == 0 && y < 66;
        (inside && (64..=67).contains(&y) && shell && !door).then_some(name)
    }
}

#[test]
fn dirt_and_stone_huts_are_ordinary_ground_and_planks_huts_are_left_alone() {
    // owner's rule: dirt and stone never mark a place as somebody's (stone-like ground)
    let none = Rules::default();
    for name in ["dirt", "stone"] {
        for p in [(0, 65, 2), (4, 64, 4), (2, 67, 2), (2, 63, 2)] {
            assert!(may(hut(name), &none, p), "{name} {p:?}");
        }
    }
    // a hut of planks is somebody's: left alone
    for p in [(0, 65, 2), (4, 64, 4), (2, 67, 2), (2, 63, 2)] {
        assert!(!may(hut("oak_planks"), &none, p), "planks {p:?}");
    }
}

#[test]
fn a_flat_wall_alone_is_left_alone() {
    // a lone wall of planks is somebody's (a dirt wall is ordinary ground: see the hut test)
    let wall = |(x, y, z): Cell| (x == 0 && (0..3).contains(&z) && (64..67).contains(&y)).then_some("oak_planks");
    assert!(!may(wall, &Rules::default(), (0, 65, 1)));
}

#[test]
fn signs_of_people_shield_the_ground_around() {
    let none = Rules::default();
    for sign in ["farmland", "dirt_path", "wheat", "torch", "oak_door", "white_bed", "glass", "chest"] {
        let one = move |c: Cell| (c == (0, 64, 0)).then_some(sign);
        assert!(!may(one, &none, (6, 63, 0)), "{sign}");
        assert!(may(one, &none, (9, 63, 0)), "{sign}");
    }
    // the bot's own torch or chest says nothing
    let one = |c: Cell| (c == (0, 64, 0)).then_some("torch");
    let mut rules = Rules::default();
    rules.own.insert(BlockPos::new(0, 64, 0));
    assert!(may(one, &rules, (5, 63, 0)));
}

#[test]
fn a_log_wall_beside_a_tree_is_not_felled() {
    let build = |(x, y, z): Cell| match (x, y, z) {
        (0..=3, 64..=65, 0) => Some("oak_log"),
        (-1..=1, 66, -1..=1) => Some("oak_leaves"),
        _ => None,
    };
    assert!(!may(build, &Rules::default(), (0, 64, 0)));
}

#[test]
fn digging_stays_inside_the_allowed_areas() {
    let mut rules = Rules { within: Some(Vec::new()), ..Rules::default() };
    let open = |_: Cell| None;
    assert!(!may(open, &rules, (0, 63, 0)), "nowhere allowed");
    rules.within = Some(vec![Area::new((-2, -2), (2, 2)), Area::new((10, 0), (12, 0))]);
    assert!(may(open, &rules, (0, 63, 0)) && may(open, &rules, (11, 63, 0)));
    assert!(!may(open, &rules, (5, 63, 0)));
    rules.areas.push(Area::new((0, 0), (0, 0)));
    assert!(!may(open, &rules, (0, 63, 0)), "protected wins");
}

#[test]
fn the_cell_question_gives_the_same_answer_as_the_full_scan() {
    use super::structure::{built_near, built_near_with, CELL};
    let world = |p: BlockPos| Some(if (p.x, p.y, p.z) == (3, 1, -2) { "torch" } else { "stone" });
    let own = |_: BlockPos| false;
    let at = BlockPos::new(0, 0, 0);
    let truth = |c: (i32, i32, i32)| {
        (0..CELL).any(|x| (0..CELL).any(|y| (0..CELL).any(|z| world(BlockPos::new(c.0 * CELL + x, c.1 * CELL + y, c.2 * CELL + z)) == Some("torch"))))
    };
    assert_eq!(built_near_with(&world, &own, at, &truth), built_near(&world, &own, at));
    assert!(built_near_with(&world, &own, at, &truth).is_some());
    assert!(built_near_with(&world, &own, at, &|_| false).is_none());
    assert!(built_near_with(&world, &own, BlockPos::new(30, 0, 0), &truth).is_none());
}
