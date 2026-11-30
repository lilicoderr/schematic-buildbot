//! The stronghold runners against a scripted body: frame filling, corridor search, eyes and
//! the staircase.

use super::body::StrongBody;
use super::dig::never_dug;
use super::eyes::EYE;
use super::portal_room::{fill_frames, find_room, FRAME};
use super::run::{dig_in, locate, make_eyes, throw_once, ticks_to_dawn, walk_toward, Config, Thrown};
use crate::nav::Cell;
use crate::survival::act::error::{fail, Result};
use crate::survival::nether::world::View;
use crate::world::{BlockPos, Face, Vec3};
use std::collections::HashMap;

struct Fake {
    base: fn(BlockPos) -> &'static str,
    edits: HashMap<BlockPos, &'static str>,
    /// Blocks further than this from the bot (sideways) are unloaded.
    window: Option<i32>,
    at: Cell,
    inv: HashMap<&'static str, i32>,
    frames: HashMap<BlockPos, bool>,
    dug: Vec<BlockPos>,
    flights: Vec<Vec<Vec3>>,
    thrown: usize,
    opened: Vec<BlockPos>,
    time: i64,
    sheltered: u32,
    /// Passes of game time until the world below the bot has loaded.
    blind: u32,
    /// Travel that never moves (blocked in the last blocks).
    rooted: bool,
    /// The next travel ends a block off its route and reports it.
    stumble: bool,
    /// Travel refuses legs that end beyond this box ((x range), (z range)) as having no way.
    blocked: Option<((i32, i32), (i32, i32))>,
}

fn flat(p: BlockPos) -> &'static str {
    if p.y <= 63 { "stone" } else { "air" }
}

impl Fake {
    fn new(base: fn(BlockPos) -> &'static str, at: Cell) -> Self {
        Fake { base, edits: HashMap::new(), window: None, at, inv: HashMap::new(), frames: HashMap::new(), dug: vec![], flights: vec![], thrown: 0, opened: vec![], time: 1000, sheltered: 0, blind: 0, rooted: false, stumble: false, blocked: None }
    }
    fn set(&mut self, x: i32, y: i32, z: i32, name: &'static str) {
        self.edits.insert(BlockPos::new(x, y, z), name);
    }
}

impl View for Fake {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        if self.blind > 0 {
            return None;
        }
        if self.window.is_some_and(|w| (p.x - self.at.0).abs() > w || (p.z - self.at.2).abs() > w) {
            return None;
        }
        Some(self.edits.get(&p).copied().unwrap_or_else(|| (self.base)(p)))
    }
    fn fluid_level(&self, _: BlockPos) -> Option<u8> {
        None
    }
}

impl StrongBody for Fake {
    fn cell(&self) -> Cell {
        self.at
    }
    fn feet(&self) -> Vec3 {
        Vec3::new(f64::from(self.at.0) + 0.5, f64::from(self.at.1), f64::from(self.at.2) + 0.5)
    }
    fn count(&self, item: &str) -> i32 {
        self.inv.get(item).copied().unwrap_or(0)
    }
    fn walk(&mut self, route: &[Cell]) -> Result<()> {
        assert_eq!(route.first(), Some(&self.at));
        for c in route {
            for y in [c.1, c.1 + 1] {
                let p = BlockPos::new(c.0, y, c.2);
                let closed = self.block(p).is_some_and(|n| n.ends_with("_door")) && !self.opened.contains(&BlockPos::new(c.0, c.1, c.2));
                assert!(!closed, "walked through a closed door at {p:?}");
            }
        }
        for w in route.windows(2) {
            assert_eq!((w[0].0 - w[1].0).abs() + (w[0].2 - w[1].2).abs(), 1, "{route:?}");
            assert!((-3..=1).contains(&(w[1].1 - w[0].1)));
        }
        self.at = *route.last().unwrap();
        Ok(())
    }
    fn dig(&mut self, at: BlockPos) -> Result<()> {
        let n = self.block(at).unwrap();
        assert!(never_dug(n).is_none(), "dug {n} at {at:?}");
        self.dug.push(at);
        self.edits.insert(at, "air");
        if n.ends_with("_door") {
            // both halves of a door go together
            self.edits.insert(BlockPos::new(at.x, at.y + 1, at.z), "air");
        }
        Ok(())
    }
    fn craft_eyes(&mut self, times: i32) -> Result<i32> {
        assert!(self.count("blaze_powder") >= times && self.count("ender_pearl") >= times);
        *self.inv.entry("blaze_powder").or_default() -= times;
        *self.inv.entry("ender_pearl").or_default() -= times;
        *self.inv.entry(EYE).or_default() += times;
        Ok(times)
    }
    fn craft_powder(&mut self, times: i32) -> Result<i32> {
        *self.inv.entry("blaze_rod").or_default() -= times;
        *self.inv.entry("blaze_powder").or_default() += 2 * times;
        Ok(times)
    }
    fn throw_eye(&mut self) -> Result<Vec<Vec3>> {
        if self.count(EYE) == 0 {
            return fail("no eye");
        }
        *self.inv.entry(EYE).or_default() -= 1;
        self.thrown += 1;
        Ok(self.flights[self.thrown - 1].clone())
    }
    fn collect_eyes(&mut self) -> Result<i32> {
        Ok(0)
    }
    fn use_on(&mut self, item: &str, block: BlockPos, _: Face, _: Vec3) -> Result<()> {
        assert_eq!(item, EYE);
        assert!(self.count(EYE) > 0);
        if self.frames.get(&block) == Some(&false) {
            self.frames.insert(block, true);
            *self.inv.entry(EYE).or_default() -= 1;
        }
        if self.frames.values().all(|&e| e) {
            for (x, z) in (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))) {
                self.set(10 + x, 64, 10 + z, "end_portal");
            }
        }
        Ok(())
    }
    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos> {
        self.edits.iter().filter(|(_, n)| names.contains(n)).map(|(p, _)| *p).take(limit).collect()
    }
    fn frame_eye(&self, at: BlockPos) -> Option<bool> {
        self.frames.get(&at).copied()
    }
    fn open_door(&mut self, at: BlockPos) -> Result<()> {
        assert!(self.block(at).is_some_and(|n| n.starts_with("oak")), "only wooden doors are opened by hand");
        self.opened.push(at);
        Ok(())
    }
    fn shelter(&mut self, _: u32) -> Result<()> {
        self.sheltered += 1;
        self.time = 0;
        Ok(())
    }
    fn day_time(&self) -> Option<i64> {
        Some(self.time)
    }
    fn pass(&mut self, _: u32) -> Result<()> {
        self.blind = self.blind.saturating_sub(1);
        Ok(())
    }
    fn travel(&mut self, goal: Cell, _: i32) -> Result<()> {
        if self.blocked.is_some_and(|((x0, x1), (z0, z1))| self.at.0 < x0 && (x0..=x1).contains(&goal.0) == false && goal.0 > x1 && (z0..=z1).contains(&self.at.2) && (z0..=z1).contains(&goal.2)) {
            return crate::survival::act::error::fail("no safe way across the lake");
        }
        if std::mem::take(&mut self.stumble) {
            return crate::survival::act::error::fail("the walk ended at (0, 0, 0) instead of (1, 1, 1)");
        }
        if !self.rooted {
            self.at = goal;
        }
        Ok(())
    }
}

/// A 5 by 5 ring of frames (corners left out) around a 3 by 3 pit, centred on (10, 10).
fn portal_room(eyes: i32, filled: usize) -> Fake {
    let mut f = Fake::new(flat, (10, 64, 4));
    let mut n = 0;
    for x in 8..=12 {
        for z in 8..=12 {
            let edge = x == 8 || x == 12 || z == 8 || z == 12;
            let corner = (x == 8 || x == 12) && (z == 8 || z == 12);
            if edge && !corner {
                f.set(x, 64, z, FRAME);
                f.frames.insert(BlockPos::new(x, 64, z), n < filled);
                n += 1;
            }
        }
    }
    f.inv.insert(EYE, eyes);
    f
}

#[test]
fn fills_every_empty_frame_and_sees_the_portal() {
    let mut f = portal_room(12, 3);
    f.inv.insert(EYE, 9);
    let fill = fill_frames(&mut f).unwrap();
    assert_eq!(fill.placed, 9);
    assert!(fill.still_empty.is_empty());
    assert_eq!(fill.portal_blocks, 9);
    assert!(fill.open());
    assert_eq!(f.count(EYE), 0);
}

#[test]
fn a_room_forty_odd_blocks_away_is_walked_to_in_legs() {
    let mut f = portal_room(12, 0);
    f.at = (10, 64, -37);
    let fill = fill_frames(&mut f).unwrap();
    assert_eq!(fill.placed, 12);
    assert!(fill.open());
}

#[test]
fn a_room_behind_a_wall_is_dug_into_but_never_through_infested_blocks() {
    let mut f = portal_room(12, 0);
    f.at = (10, 64, -2);
    // a wall around the room, wider than the route looks, with infested bricks where the
    // straight way in is
    for i in -60..=60 {
        for y in 64..=66 {
            for z in [3, 4] {
                f.set(i, y, z, if i == 10 { "infested_stone_bricks" } else { "stone_bricks" });
            }
        }
    }
    let fill = fill_frames(&mut f).unwrap();
    assert!(fill.open(), "{fill:?} at {:?} dug {:?}", f.at, f.dug);
    assert!(f.dug.iter().all(|p| f.block(*p) == Some("air")));
    assert!(!f.dug.is_empty());
}

#[test]
fn too_few_eyes_stop_before_any_is_placed() {
    let mut f = portal_room(5, 0);
    assert!(fill_frames(&mut f).is_err());
    assert!(f.frames.values().all(|&e| !e));
}

#[test]
fn a_full_portal_needs_no_eyes() {
    let mut f = portal_room(0, 12);
    let fill = fill_frames(&mut f).unwrap();
    assert_eq!(fill.placed, 0);
}

fn corridor(p: BlockPos) -> &'static str {
    if p.z == 0 && (64..=65).contains(&p.y) && (0..=100).contains(&p.x) { "air" } else { "stone" }
}

#[test]
fn the_search_walks_the_corridor_until_the_room_is_loaded() {
    let mut f = Fake::new(corridor, (0, 64, 0));
    f.window = Some(25);
    f.set(60, 64, 1, FRAME);
    f.frames.insert(BlockPos::new(60, 64, 1), false);
    let frames = find_room(&mut f).unwrap();
    assert_eq!(frames.all, vec![BlockPos::new(60, 64, 1)]);
    assert!(f.at.0 >= 35, "{:?}", f.at);
}

#[test]
fn a_dead_end_is_reported() {
    let mut f = Fake::new(corridor, (0, 64, 0));
    f.window = Some(200);
    assert!(find_room(&mut f).is_err());
}

#[test]
fn eyes_are_crafted_from_rods_and_pearls() {
    let mut f = Fake::new(flat, (0, 64, 0));
    f.inv.extend([("blaze_rod", 3), ("blaze_powder", 4), ("ender_pearl", 20), (EYE, 2)]);
    let missing = make_eyes(&mut f, 14).unwrap();
    assert_eq!(f.count(EYE), 12);
    assert_eq!(missing, vec!["2 more blaze_powder (or 1 blaze_rod)".to_string()]);
    f.inv.insert("ender_pearl", 0);
    assert_eq!(make_eyes(&mut f, 20).unwrap().len(), 2);
}

#[test]
fn a_throw_gives_a_line_and_a_dive_is_recognised() {
    let mut f = Fake::new(flat, (0, 64, 0));
    f.inv.insert(EYE, 2);
    let v = |x: f64, y: f64, z: f64| Vec3::new(x, y, z);
    f.flights = vec![vec![v(0.0, 65.0, 0.0), v(3.0, 66.0, 4.0), v(6.0, 67.0, 8.0)], vec![v(0.0, 65.0, 0.0), v(1.0, 64.0, 0.0), v(1.5, 63.0, 0.0)]];
    let Thrown::Line(t) = throw_once(&mut f).unwrap() else { panic!() };
    assert!((t.dir.0 - 0.6).abs() < 1e-9 && (t.dir.1 - 0.8).abs() < 1e-9);
    assert_eq!(throw_once(&mut f).unwrap(), Thrown::Dive);
}

#[test]
fn dawn_comes_after_dusk() {
    assert_eq!(ticks_to_dawn(6000), 0);
    assert_eq!(ticks_to_dawn(13000), 11000);
}

fn hillside(p: BlockPos) -> &'static str {
    if p.x == 6 && p.y < 62 && p.y > 30 {
        "stone_bricks"
    } else if p.x > 6 && p.x < 12 && p.y < 62 && p.y > 30 {
        "air"
    } else if p.y <= 63 {
        "stone"
    } else {
        "air"
    }
}

#[test]
fn the_staircase_goes_down_sideways_and_breaks_into_the_wall() {
    let mut f = Fake::new(hillside, (0, 64, 0));
    dig_in(&mut f).unwrap();
    // never straight down: no dug column was entered from directly above
    let mut cols: Vec<(i32, i32)> = f.dug.iter().map(|p| (p.x, p.z)).collect();
    cols.dedup();
    assert!(cols.len() >= 5, "{cols:?}");
    assert!(f.dug.iter().any(|p| p.x == 6), "{:?}", f.dug);
    assert!(f.at.1 < 64);
}

#[test]
fn infested_bricks_are_walked_around() {
    fn trap(p: BlockPos) -> &'static str {
        if p.x == 1 && p.z == 0 && p.y <= 64 && p.y >= 62 { "infested_stone_bricks" } else { hillside(p) }
    }
    let mut f = Fake::new(trap, (0, 64, 0));
    dig_in(&mut f).unwrap();
    assert!(f.dug.iter().all(|p| !(p.x == 1 && p.z == 0)));
}

fn doored(p: BlockPos) -> &'static str {
    let door = p.z == 0 && (64..=65).contains(&p.y);
    match p.x {
        10 if door => "oak_door",
        20 if door => "iron_door",
        _ => corridor(p),
    }
}

#[test]
fn wooden_doors_are_opened_and_iron_doors_are_broken() {
    let mut f = Fake::new(doored, (0, 64, 0));
    f.window = Some(25);
    f.set(60, 64, 1, FRAME);
    f.frames.insert(BlockPos::new(60, 64, 1), false);
    find_room(&mut f).unwrap();
    assert_eq!(f.opened, vec![BlockPos::new(10, 64, 0)]);
    assert_eq!(f.edits.get(&BlockPos::new(20, 64, 0)), Some(&"air"));
    assert!(f.at.0 >= 35);
}

fn stairs_and_slabs(p: BlockPos) -> &'static str {
    match (p.y, p.z, p.x) {
        (63, 0, 5..=15) => "stone_brick_slab",
        (63, 0, 16..=26) => "stone_brick_stairs",
        _ => corridor(p),
    }
}

#[test]
fn stairs_and_slabs_do_not_stop_the_route() {
    let mut f = Fake::new(stairs_and_slabs, (0, 64, 0));
    f.window = Some(25);
    f.set(60, 64, 1, FRAME);
    f.frames.insert(BlockPos::new(60, 64, 1), false);
    find_room(&mut f).unwrap();
    assert!(f.at.0 >= 35);
}

#[test]
fn night_far_from_the_goal_is_spent_in_a_shelter() {
    let mut f = Fake::new(flat, (0, 64, 0));
    f.time = 14000;
    walk_toward(&mut f, (300.0, 0.0), 2).unwrap();
    assert_eq!(f.sheltered, 1);
    assert!(f.at.0 >= 298);
}

#[test]
fn the_seed_snaps_the_estimate() {
    use super::triangulate::Throw;
    let cfg = Config { seed_strongholds: vec![(-1600, 1400), (1500, -2200)] };
    let line = |from: (f64, f64)| {
        let (dx, dz) = (1500.0 - from.0, -2200.0 - from.1);
        let l = dx.hypot(dz);
        Throw { from, dir: (dx / l, dz / l) }
    };
    assert_eq!(locate(&[line((0.0, 0.0)), line((300.0, 50.0))], &cfg), Some((1500.0, -2200.0)));
}

#[test]
fn ground_still_loading_is_waited_for_not_given_up_on() {
    // the live run joined high in the air: the chunks below arrived a moment after the first leg
    let mut f = Fake::new(flat, (0, 200, 0));
    f.blind = 3;
    walk_toward(&mut f, (100.0, 0.0), 2).unwrap();
    assert!(f.at.0 >= 98);
}

#[test]
fn a_walk_that_cannot_close_the_last_blocks_still_arrives() {
    // live: stopped 2.6 blocks from the throw spot (within 2) and failed the whole search
    let mut f = Fake::new(flat, (0, 64, 0));
    f.rooted = true;
    walk_toward(&mut f, (2.3, 1.3), 2).unwrap();
    assert!(walk_toward(&mut f, (30.0, 0.0), 2).is_err());
}

/// A lake between the bot and the goal: the straight leg ends on the far shore, the way round
/// is open to the north.
fn lake(p: BlockPos) -> &'static str {
    if p.y == 63 && (0..=40).contains(&p.x) && (-30..=30).contains(&p.z) {
        return "water";
    }
    flat(p)
}

#[test]
fn a_lake_in_the_way_is_walked_round() {
    let mut f = Fake::new(lake, (-10, 64, 0));
    f.blocked = Some(((0, 40), (-30, 30)));
    walk_toward(&mut f, (60.0, 0.0), 2).unwrap();
    assert!(f.at.0 >= 58);
}

#[test]
fn a_walk_that_ends_off_its_route_is_tried_again() {
    // live: ended one block high on a ledge and the whole search failed
    let mut f = Fake::new(flat, (0, 64, 0));
    f.stumble = true;
    walk_toward(&mut f, (100.0, 0.0), 2).unwrap();
    assert!(f.at.0 >= 98);
}
