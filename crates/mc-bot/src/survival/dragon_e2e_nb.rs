//! The hands of the end-to-end body near lava and portals (the Nether runners' view of it), and
//! the portal trips between dimensions.

use super::dragon_e2e::{PERIOD, RUIN};
use super::dragon_e2e_body::E2e;
use crate::nav::{cell_feet, Cell};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::terrain::visible_face;
use crate::survival::nether::body::NetherBody;
use crate::survival::nether::dimension::Dim;
use crate::survival::nether::frame::best_frame;
use crate::survival::nether::lava::face_aim_from;
use crate::survival::nether::world::{open, solid, View};
use crate::survival::run::body::{soft, Res};
use crate::world::{eye_to_box, BlockPos, Face, Vec3, EYE_HEIGHT};

fn block_name(item: &str) -> &'static str {
    crate::survival::plan::data::Data::get().blocks.get_key_value(item).map(|b| &**b.0).unwrap_or("cobblestone")
}

impl E2e {
    pub fn raw(&self, p: BlockPos) -> &'static str {
        self.m.changed.get(&p).copied().unwrap_or_else(|| (self.m.terrain)(p))
    }
    fn n(&self, item: &str) -> i32 {
        (self.m.inv.items.get(item).copied().unwrap_or(0) + self.m.inv.tools.iter().filter(|t| t.0 == item).count() as u32) as i32
    }
    fn add(&mut self, item: &str, d: i32) {
        let e = self.m.inv.items.entry(item.to_string()).or_insert(0);
        *e = (*e as i32 + d).max(0) as u32;
        self.m.inv.items.retain(|_, n| *n > 0);
    }
    fn me(&self) -> Vec3 {
        cell_feet(self.m.feet)
    }
    fn eye(&self) -> Vec3 {
        let f = self.me();
        Vec3::new(f.x, f.y + EYE_HEIGHT, f.z)
    }
    /// Blocks worth finding by name (the mock cannot scan the whole world): the lava pool, the
    /// pond, and everything the bot changed.
    fn features(&self) -> Vec<BlockPos> {
        let mut v: Vec<BlockPos> = self.m.changed.keys().copied().collect();
        if self.dim == Dim::Overworld {
            let (cx, cz) = (self.m.feet.0.div_euclid(PERIOD), self.m.feet.2.div_euclid(PERIOD));
            for (ox, oz) in (cx - 1..=cx + 1).flat_map(|a| (cz - 1..=cz + 1).map(move |b| (a * PERIOD, b * PERIOD))) {
                for (x, y) in (RUIN.0..RUIN.0 + 4).flat_map(|x| (63..=65).map(move |y| (x, y))) {
                    v.push(BlockPos::new(ox + x, y, oz + RUIN.1));
                }
                for (x, z) in (30..34).flat_map(|x| (30..34).map(move |z| (x, z))) {
                    v.push(BlockPos::new(ox + x, 63, oz + z));
                }
                for (x, z) in (20..23).flat_map(|x| (86..89).map(move |z| (x, z))) {
                    v.extend([62, 63].map(|y| BlockPos::new(ox + x, y, oz + z)));
                }
            }
        }
        v
    }
    /// The first solid cell on the ray through `aim`, the cell before it, and the cells passed.
    fn ray(&self, aim: Vec3) -> Option<(BlockPos, BlockPos, Vec<BlockPos>)> {
        let e = self.eye();
        let d = (aim.x - e.x, aim.y - e.y, aim.z - e.z);
        let len = e.dist(aim);
        let mut passed: Vec<BlockPos> = Vec::new();
        for i in 0..2000 {
            let f = f64::from(i) * 0.01 / len;
            let p = BlockPos::new((e.x + d.0 * f).floor() as i32, (e.y + d.1 * f).floor() as i32, (e.z + d.2 * f).floor() as i32);
            if solid(self, p) {
                return passed.last().copied().map(|before| (p, before, passed.clone()));
            }
            if passed.last() != Some(&p) {
                passed.push(p);
            }
        }
        None
    }
    fn placed(&mut self, item: &'static str, at: BlockPos) -> Result<()> {
        let f = self.me();
        let body = (f.x - at.x as f64 - 0.5).abs() < 0.8 && (f.z - at.z as f64 - 0.5).abs() < 0.8 && f.y + 1.8 > at.y as f64 && f.y < at.y as f64 + 1.0;
        if body || !open(self, at) || self.n(item) < 1 {
            return fail(format!("cannot place {item} at {at:?}"));
        }
        self.add(item, -1);
        self.m.changed.insert(at, item);
        self.mine.insert(at);
        Ok(())
    }

    /// Step into the portal beside the bot (see `Body::use_portal`): the other side is at
    /// x/8, z/8 (searched 16 around) coming from the Overworld, at 8x (searched 128 around)
    /// coming back; a portal that is not there yet is made.
    pub fn portal_trip(&mut self) -> Res<()> {
        let f = self.m.feet;
        let near = |name: &str| {
            (-3..=3).flat_map(|dx| (-3..=3).flat_map(move |dz| (-2..=2).map(move |dy| BlockPos::new(f.0 + dx, f.1 + dy, f.2 + dz)))).find(|&p| self.raw(p) == name)
        };
        if self.dim == Dim::Overworld && near("end_portal").is_some() {
            self.switch(Dim::End, (100, 49, 0));
            if self.sim.tick > 0 {
                self.sim.arrive();
            }
            return Ok(());
        }
        if near("nether_portal").is_none() || !matches!(self.dim, Dim::Overworld | Dim::Nether) {
            return soft("no portal beside the bot");
        }
        let (to, tx, tz, reach) = if self.dim == Dim::Overworld { (Dim::Nether, f.0.div_euclid(8), f.2.div_euclid(8), 16) } else { (Dim::Overworld, f.0 * 8, f.2 * 8, 128) };
        let s = self.saved.get_mut(&to).expect("the other dimension exists");
        // the lowest, westmost block of an existing portal there: the choice must not depend on map order
        let linked = s.changed.iter().filter(|e| *e.1 == "nether_portal").map(|e| *e.0).filter(|p| (p.x - tx).abs() <= reach && (p.z - tz).abs() <= reach).min_by_key(|p| (p.y, p.x, p.z));
        let base = match linked {
            Some(p) => p,
            None => {
                for dx in 0..2 {
                    for dy in 0..3 {
                        s.changed.insert(BlockPos::new(tx + dx, 64 + dy, tz), "nether_portal");
                    }
                }
                BlockPos::new(tx, 64, tz)
            }
        };
        // stand on the ground beside it, as the server puts the player
        let ground = |c: Cell| {
            let at = |x, y, z| { let p = BlockPos::new(x, y, z); s.changed.get(&p).copied().unwrap_or_else(|| (s.terrain)(p)) };
            let open = |n: &str| crate::survival::nether::world::is_open_name(n);
            !open(at(c.0, c.1 - 1, c.2)) && open(at(c.0, c.1, c.2)) && open(at(c.0, c.1 + 1, c.2))
        };
        let spot = [(0, 2), (0, -2), (2, 0), (-2, 0), (1, 2), (1, -2)].iter()
            .flat_map(|d| (-3..=3).map(move |dy| (base.x + d.0, base.y + dy, base.z + d.1)))
            .find(|&c| ground(c));
        let Some(at) = spot else { return soft("no ground beside the portal on the other side") };
        self.switch(to, at);
        Ok(())
    }
}

impl View for E2e {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        Some(self.raw(p))
    }
    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        matches!(self.raw(p), "water" | "lava").then_some(0)
    }
}

impl NetherBody for E2e {
    fn cell(&self) -> Cell {
        self.m.feet
    }
    fn count(&self, item: &str) -> i32 {
        self.n(item)
    }
    fn walk(&mut self, route: &[Cell]) -> Result<()> {
        assert_eq!(route.first(), Some(&self.m.feet), "a route starts where the bot stands");
        for w in route.windows(2) {
            assert_eq!((w[0].0 - w[1].0).abs() + (w[0].2 - w[1].2).abs(), 1, "{route:?}");
            assert!((-2..=1).contains(&(w[1].1 - w[0].1)));
        }
        self.m.feet = route[route.len() - 1];
        Ok(())
    }
    fn sneak(&mut self, on: bool) -> Result<()> {
        self.sneaking = on;
        Ok(())
    }
    fn creep_to(&mut self, point: Vec3) -> Result<()> {
        assert!(self.sneaking, "bridges are walked sneaking");
        self.m.feet = crate::nav::feet_cell(point);
        Ok(())
    }
    fn place(&mut self, item: &str, at: BlockPos) -> Result<()> {
        const SIDES: [Face; 6] = [Face::Down, Face::North, Face::South, Face::West, Face::East, Face::Up];
        let eye = self.eye();
        let seen = SIDES.iter().any(|&side| {
            let support = at.offset(side);
            let hit = visible_face(&|p| solid(self, p), eye, support);
            solid(self, support) && eye_to_box(self.me(), support) <= 4.5 && hit.is_some_and(|h| h.0 == side.opposite())
        });
        if !seen {
            return fail(format!("no visible face to place {item} at {at:?} from {:?}", self.m.feet));
        }
        self.placed(block_name(item), at)
    }
    fn place_against(&mut self, item: &str, support: BlockPos, face: Face) -> Result<()> {
        if !solid(self, support) || face_aim_from(self, self.me(), support, face).is_none() {
            return fail(format!("cannot see the {face:?} face of {support:?} from {:?}", self.m.feet));
        }
        self.placed(block_name(item), support.offset(face))
    }
    fn dig(&mut self, at: BlockPos) -> Result<()> {
        let seen = visible_face(&|p| solid(self, p), self.eye(), at).is_some();
        let c = self.m.feet;
        if !seen || (at.y < c.1 && at.x == c.0 && at.z == c.2) || eye_to_box(self.me(), at) > 4.5 {
            return fail(format!("cannot dig {at:?} from {c:?}"));
        }
        let was = self.raw(at);
        self.add(if was == "stone" { "cobblestone" } else { was }, 1);
        self.m.changed.insert(at, "air");
        Ok(())
    }
    fn use_on(&mut self, item: &str, block: BlockPos, face: Face, _aim: Vec3) -> Result<()> {
        assert_eq!(item, "flint_and_steel");
        if self.n(item) < 1 || face_aim_from(self, self.me(), block, face).is_none() {
            return fail("cannot light");
        }
        match best_frame(self, &[block], 10) {
            Some((f, s)) if s.blocked.is_empty() => {
                for p in f.interior() {
                    self.m.changed.insert(p, "nether_portal");
                }
            }
            _ => {
                self.m.changed.insert(block.offset(face), "fire");
            }
        }
        Ok(())
    }
    fn use_bucket(&mut self, item: &str, aim: Vec3) -> Result<()> {
        if self.n(item) < 1 {
            return fail(format!("no {item}"));
        }
        let e = self.eye();
        let past = Vec3::new(aim.x + (aim.x - e.x) * 0.02, aim.y + (aim.y - e.y) * 0.02, aim.z + (aim.z - e.z) * 0.02);
        let Some((_, before, passed)) = self.ray(past) else { return fail("the bucket ray hit nothing") };
        if item == "bucket" {
            let Some(p) = passed.into_iter().find(|&p| self.fluid_level(p) == Some(0)) else { return fail("no source on the ray") };
            let full = if self.raw(p) == "lava" { "lava_bucket" } else { "water_bucket" };
            self.m.changed.insert(p, "air");
            self.add("bucket", -1);
            self.add(full, 1);
            return Ok(());
        }
        let fluid = if item == "lava_bucket" { "lava" } else { "water" };
        self.m.changed.insert(before, fluid);
        if fluid == "water" {
            let touched = [before.below(), before.offset(Face::North), before.offset(Face::South), before.offset(Face::East), before.offset(Face::West)];
            for p in touched.into_iter().filter(|&p| self.raw(p) == "lava").collect::<Vec<_>>() {
                let level = self.fluid_level(p);
                self.m.changed.insert(p, crate::survival::nether::lava::water_meets_lava(level));
            }
        }
        self.add(item, -1);
        self.add("bucket", 1);
        Ok(())
    }
    fn wait_block(&mut self, at: BlockPos, done: &dyn Fn(&str) -> bool, _ticks: u32) -> Result<bool> {
        Ok(done(self.raw(at)))
    }
    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos> {
        let me = self.me();
        let mut found: Vec<BlockPos> = self.features().into_iter().filter(|&p| names.contains(&self.raw(p)) && (p.x - self.m.feet.0).abs() <= 64 && (p.z - self.m.feet.2).abs() <= 64).collect();
        found.sort_by(|a, b| me.dist(a.center()).total_cmp(&me.dist(b.center())));
        found.dedup();
        found.truncate(limit);
        found
    }
    fn is_protected(&self, _at: BlockPos) -> bool {
        false
    }
    fn placed_by_me(&self, at: BlockPos) -> bool {
        self.mine.contains(&at)
    }
    fn drops(&self, item: &str) -> Vec<Vec3> {
        self.m.drops.iter().filter(|d| d.1 == item).map(|d| d.0.center()).collect()
    }
}
