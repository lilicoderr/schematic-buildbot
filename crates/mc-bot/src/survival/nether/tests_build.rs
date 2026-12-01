//! A synthetic body that enforces what the server and the hands enforce (adjacent steps,
//! reach, a visible face, items in the pack), and the portal and bridge runners on it.

use super::body::{lake_ahead, NetherBody, ROW_WIDTH};
use super::frame::{best_frame, inspect, Axis, Frame};
use super::lava::face_aim_from;
use super::portal_build::find_site;
use super::run;
use super::world::synth::Synth;
use super::world::{open, solid, View};
use crate::nav::{cell_feet, Cell};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::terrain::visible_face;
use crate::world::{eye_to_box, BlockPos, Face, Vec3, EYE_HEIGHT};
use std::collections::HashMap;

pub struct Fake {
    pub world: Synth,
    pub feet: Vec3,
    pub inv: HashMap<&'static str, i32>,
    pub sneaking: bool,
    /// The water bucket refuses to empty.
    pub dry_water: bool,
    pub mine: std::collections::HashSet<BlockPos>,
    /// Bridges over lava along +x when asked (the gap bridge of the live body, in short).
    pub bridges: bool,
    pub gap_calls: u32,
    /// A boat can be rowed (the far shore is where the water ends along the line).
    pub boat: bool,
    /// Looks for threats between stretches of a walk, and a sidestep to make at the first.
    pub looks: u32,
    pub dodge_once: Option<(i32, i32)>,
    /// Mobs in sight (type id, distance) and the armor worn.
    pub mobs: Vec<(i32, f64)>,
    pub armor: Vec<&'static str>,
    /// Every cell walked through, in order.
    pub trail: Vec<Cell>,
}

pub fn name(s: &str) -> &'static str {
    const KNOWN: [&str; 12] = [
        "obsidian", "cobblestone", "flint_and_steel", "lava_bucket", "water_bucket", "bucket", "netherrack", "quartz",
        "diamond_pickaxe", "nether_quartz_ore", "stone", "lava",
    ];
    KNOWN.iter().find(|k| **k == s).copied().unwrap_or("?")
}

impl Fake {
    pub fn new(world: Synth, cell: Cell, items: &[(&'static str, i32)]) -> Self {
        Fake { world, feet: cell_feet(cell), inv: items.iter().copied().collect(), sneaking: false, mine: Default::default(), dry_water: false, bridges: false, gap_calls: 0, boat: false, looks: 0, dodge_once: None, mobs: Vec::new(), armor: Vec::new(), trail: Vec::new() }
    }

    fn eye(&self) -> Vec3 {
        Vec3::new(self.feet.x, self.feet.y + EYE_HEIGHT, self.feet.z)
    }

    fn add(&mut self, item: &str, n: i32) {
        *self.inv.entry(name(item)).or_default() += n;
    }

    /// The first solid cell on the ray through `aim`, and the cell just before it.
    fn ray(&self, aim: Vec3) -> Option<(BlockPos, BlockPos, Vec<BlockPos>)> {
        let e = self.eye();
        let d = (aim.x - e.x, aim.y - e.y, aim.z - e.z);
        let len = e.dist(aim);
        let mut passed: Vec<BlockPos> = Vec::new();
        for i in 0..2000 {
            let f = f64::from(i) * 0.01 / len;
            let p = BlockPos::new((e.x + d.0 * f).floor() as i32, (e.y + d.1 * f).floor() as i32, (e.z + d.2 * f).floor() as i32);
            if solid(&self.world, p) {
                return passed.last().copied().map(|before| (p, before, passed.clone()));
            }
            if passed.last() != Some(&p) {
                passed.push(p);
            }
        }
        None
    }

    fn placed(&mut self, item: &str, at: BlockPos) -> Result<()> {
        let body = (self.feet.x - at.x as f64 - 0.5).abs() < 0.8
            && (self.feet.z - at.z as f64 - 0.5).abs() < 0.8
            && self.feet.y + 1.8 > at.y as f64
            && self.feet.y < at.y as f64 + 1.0;
        if body || !open(&self.world, at) || self.count(item) < 1 {
            return fail(format!("cannot place {item} at {at:?}"));
        }
        self.add(item, -1);
        self.world.set(at, name(item));
        self.mine.insert(at);
        Ok(())
    }
}

impl View for Fake {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        self.world.block(p)
    }
    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        self.world.fluid_level(p)
    }
}

impl NetherBody for Fake {
    fn mobs_near(&self) -> Vec<(i32, f64)> {
        self.mobs.clone()
    }
    fn worn(&self) -> Vec<&'static str> {
        self.armor.clone()
    }
    fn watch_threats(&mut self) -> Result<()> {
        self.looks += 1;
        if let Some((dx, dz)) = self.dodge_once.take() {
            self.feet = Vec3::new(self.feet.x + f64::from(dx), self.feet.y, self.feet.z + f64::from(dz));
        }
        Ok(())
    }
    fn cross_gap(&mut self, _goal: Cell) -> Result<bool> {
        if !self.bridges {
            return Ok(false);
        }
        self.gap_calls += 1;
        let (c, mut n) = (self.cell(), 0);
        let mut x = c.0 + 1;
        // the bot waits a little before the edge: the bridge starts where the lava does
        while x < c.0 + 4 && self.world.block(BlockPos::new(x, c.1 - 1, c.2)) != Some("lava") {
            x += 1;
        }
        while self.world.block(BlockPos::new(x, c.1 - 1, c.2)) == Some("lava") {
            self.world.set(BlockPos::new(x, c.1 - 1, c.2), name("cobblestone"));
            n += 1;
            x += 1;
        }
        self.add("cobblestone", -n);
        self.feet = cell_feet((x, c.1, c.2));
        Ok(n > 0)
    }
    fn row_over(&mut self, goal: Cell) -> Result<bool> {
        if !self.boat {
            return Ok(false);
        }
        let here = self.cell();
        if lake_ahead(&self.world, here, goal).is_none_or(|w| w < ROW_WIDTH) {
            return Ok(false);
        }
        // the boat lands the bot on the first dry cell past the water, on the line to the goal
        let water = |x: i32| self.world.block(BlockPos::new(x, here.1 - 1, here.2)) == Some("water");
        let mut x = here.0 + 1;
        while x < here.0 + 512 && !water(x) {
            x += 1;
        }
        while water(x) {
            x += 1;
        }
        self.feet = cell_feet((x, here.1, here.2));
        Ok(true)
    }
    fn cell(&self) -> Cell {
        crate::nav::feet_cell(self.feet)
    }
    fn count(&self, item: &str) -> i32 {
        self.inv.get(item).copied().unwrap_or(0)
    }
    fn walk(&mut self, route: &[Cell]) -> Result<()> {
        assert_eq!(route.first(), Some(&self.cell()));
        self.trail.extend_from_slice(route);
        for w in route.windows(2) {
            assert_eq!((w[0].0 - w[1].0).abs() + (w[0].2 - w[1].2).abs(), 1, "{route:?}");
            assert!((-2..=1).contains(&(w[1].1 - w[0].1)));
        }
        self.feet = cell_feet(route[route.len() - 1]);
        Ok(())
    }
    fn sneak(&mut self, on: bool) -> Result<()> {
        self.sneaking = on;
        Ok(())
    }
    fn creep_to(&mut self, point: Vec3) -> Result<()> {
        assert!(self.sneaking, "bridges are walked sneaking");
        assert!(self.feet.horiz_dist(point) <= 1.01);
        self.feet = point;
        Ok(())
    }
    fn place(&mut self, item: &str, at: BlockPos) -> Result<()> {
        const SIDES: [Face; 6] = [Face::Down, Face::North, Face::South, Face::West, Face::East, Face::Up];
        let eye = self.eye();
        let seen = SIDES.iter().any(|&side| {
            let support = at.offset(side);
            let hit = visible_face(&|p| solid(&self.world, p), eye, support);
            solid(&self.world, support) && eye_to_box(self.feet, support) <= 4.5 && hit.is_some_and(|h| h.0 == side.opposite())
        });
        if !seen {
            return fail(format!("no visible face to place {item} at {at:?} from {:?}", self.feet));
        }
        self.placed(item, at)
    }
    fn place_against(&mut self, item: &str, support: BlockPos, face: Face) -> Result<()> {
        if !solid(&self.world, support) || face_aim_from(&self.world, self.feet, support, face).is_none() {
            return fail(format!("cannot see the {face:?} face of {support:?} from {:?}", self.feet));
        }
        self.placed(item, support.offset(face))
    }
    fn dig(&mut self, at: BlockPos) -> Result<()> {
        let seen = visible_face(&|p| solid(&self.world, p), self.eye(), at).is_some();
        let under = at.y < self.cell().1 && at.x == self.cell().0 && at.z == self.cell().2;
        if !seen || under || eye_to_box(self.feet, at) > 4.5 {
            return fail(format!("cannot dig {at:?} from {:?}", self.feet));
        }
        let was = self.world.block(at).unwrap_or("air");
        self.add(if was == "nether_quartz_ore" { "quartz" } else { was }, 1);
        self.world.set(at, "air");
        Ok(())
    }
    fn use_on(&mut self, item: &str, block: BlockPos, face: Face, _aim: Vec3) -> Result<()> {
        assert_eq!(item, "flint_and_steel");
        if self.count(item) < 1 || face_aim_from(&self.world, self.feet, block, face).is_none() {
            return fail("cannot light");
        }
        let fire = block.offset(face);
        let found = best_frame(&self.world, &[block], 10);
        match found {
            Some((f, s)) if s.blocked.is_empty() => f.interior().into_iter().for_each(|p| self.world.set(p, "nether_portal")),
            _ => self.world.set(fire, "fire"),
        }
        Ok(())
    }
    fn use_bucket(&mut self, item: &str, aim: Vec3) -> Result<()> {
        if self.count(item) < 1 || (self.dry_water && item == "water_bucket") {
            return fail(format!("no {item}"));
        }
        // a little past the aimed point, so the ray enters the block behind the face
        let e = self.eye();
        let past = Vec3::new(aim.x + (aim.x - e.x) * 0.02, aim.y + (aim.y - e.y) * 0.02, aim.z + (aim.z - e.z) * 0.02);
        let Some((_, before, passed)) = self.ray(past) else { return fail("the bucket ray hit nothing") };
        if item == "bucket" {
            let hit = passed.into_iter().find(|&p| self.fluid_level(p) == Some(0));
            let Some(p) = hit else { return fail("no source on the ray") };
            let full = if self.block(p) == Some("lava") { "lava_bucket" } else { "water_bucket" };
            self.world.set(p, "air");
            self.add("bucket", -1);
            self.add(full, 1);
            return Ok(());
        }
        let fluid = if item == "lava_bucket" { "lava" } else { "water" };
        self.world.set(before, fluid);
        if fluid == "water" {
            let touched = [before.below(), before.offset(Face::North), before.offset(Face::South), before.offset(Face::East), before.offset(Face::West)];
            for p in touched.into_iter().filter(|&p| self.world.block(p) == Some("lava")).collect::<Vec<_>>() {
                let level = self.fluid_level(p);
                self.world.set(p, crate::survival::nether::lava::water_meets_lava(level));
            }
        }
        self.add(item, -1);
        self.add("bucket", 1);
        Ok(())
    }
    fn wait_block(&mut self, at: BlockPos, done: &dyn Fn(&str) -> bool, _ticks: u32) -> Result<bool> {
        Ok(self.block(at).is_some_and(done))
    }
    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos> {
        let mut found: Vec<BlockPos> = self.world.edits.iter().filter(|e| names.contains(&e.1 .0)).map(|e| *e.0).collect();
        found.sort_by(|a, b| self.feet.dist(a.center()).total_cmp(&self.feet.dist(b.center())));
        found.truncate(limit);
        found
    }
    fn is_protected(&self, _at: BlockPos) -> bool {
        false
    }
    fn placed_by_me(&self, at: BlockPos) -> bool {
        self.mine.contains(&at)
    }
    fn drops(&self, _item: &str) -> Vec<Vec3> {
        Vec::new()
    }
}

fn builder() -> Fake {
    Fake::new(Synth::flat("stone"), (1, 64, 8), &[("obsidian", 10), ("cobblestone", 10), ("flint_and_steel", 1)])
}

#[test]
fn builds_and_lights_a_portal_from_every_direction() {
    for axis in [Axis::X, Axis::Z] {
        for front in [1, -1] {
            let f = Frame { origin: BlockPos::new(0, 64, 0), axis, front };
            let mut body = builder();
            body.feet = cell_feet((f.at(1, 0, 5).x, 64, f.at(1, 0, 5).z));
            run::build_portal(&mut body, &f, "cobblestone").unwrap_or_else(|e| panic!("{axis:?} {front}: {e}"));
            assert!(inspect(&body, &f).lit, "{axis:?} {front}");
            assert_eq!(body.count("obsidian"), 0);
            // only the two bottom corners stay behind
            assert_eq!(body.count("cobblestone"), 8);
        }
    }
}

#[test]
fn the_build_refuses_to_start_without_supplies_or_next_to_lava() {
    let f = Frame { origin: BlockPos::new(0, 64, 0), axis: Axis::X, front: 1 };
    let mut body = builder();
    body.inv.insert("obsidian", 9);
    assert!(run::build_portal(&mut body, &f, "cobblestone").is_err());
    assert!(body.world.edits.is_empty());
    let mut body = builder();
    body.world.set(BlockPos::new(-3, 63, 0), "lava");
    assert!(run::build_portal(&mut body, &f, "cobblestone").is_err());
    let site = find_site(&body, (1, 64, 8), 24).expect("a site farther from the lava");
    assert_ne!(site.origin, f.origin);
}

#[test]
fn a_ruined_frame_is_found_with_what_it_lacks() {
    let mut w = Synth::flat("netherrack");
    let f = Frame { origin: BlockPos::new(5, 64, -3), axis: Axis::Z, front: 1 };
    let all = f.obsidian();
    all.iter().take(7).for_each(|&p| w.set(p, "obsidian"));
    let (found, state) = best_frame(&w, &all[..7], 4).unwrap();
    assert_eq!((found.origin, found.axis, state.missing.len()), (f.origin, Axis::Z, 3));
    assert!(!state.ready_to_light());
    assert!(open(&w, f.interior()[0]));
    assert!(best_frame(&w, &all[..1], 8).is_none());
}
