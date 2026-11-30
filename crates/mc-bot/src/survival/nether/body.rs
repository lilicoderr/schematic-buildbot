//! What the nether runners need from a body, and its live implementation on top of the
//! survival hands ([`Hands`]). Every action fails instead of assuming it worked.

use super::lava::face_aim_from;
use super::world::{ChunkView, View};
use crate::nav::{cell_feet, Cell};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::eat::use_item_packet;
use crate::survival::act::place::cursor;
use crate::survival::act::{ids, Hands};
use crate::world::{BlockPos, Face, Vec3};
use std::time::Duration;

pub trait NetherBody: View {
    fn cell(&self) -> Cell;
    fn count(&self, item: &str) -> i32;
    /// Walk a route of neighbouring cells that starts at the current cell.
    fn walk(&mut self, route: &[Cell]) -> Result<()>;
    fn sneak(&mut self, on: bool) -> Result<()>;
    /// Move level to `point` (only used while sneaking on a bridge).
    fn creep_to(&mut self, point: Vec3) -> Result<()>;
    /// Place the block `item` into `at` from where the bot is.
    fn place(&mut self, item: &str, at: BlockPos) -> Result<()>;
    /// Place `item` by clicking exactly `face` of `support` (for blocks hung sideways).
    fn place_against(&mut self, item: &str, support: BlockPos, face: Face) -> Result<()>;
    /// Break the block at `at` from where the bot is.
    fn dig(&mut self, at: BlockPos) -> Result<()>;
    /// Click `face` of `block` at `aim` holding `item`.
    fn use_on(&mut self, item: &str, block: BlockPos, face: Face, aim: Vec3) -> Result<()>;
    /// Use a bucket while looking at `aim`; done once the inventory changed.
    fn use_bucket(&mut self, item: &str, aim: Vec3) -> Result<()>;
    /// Wait up to `ticks` for the block at `at` to satisfy `done`.
    fn wait_block(&mut self, at: BlockPos, done: &dyn Fn(&str) -> bool, ticks: u32) -> Result<bool>;
    /// Loaded blocks of these names, nearest first.
    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos>;
    /// Cells nobody may gather: the caller's protect list and the bot's own blocks.
    fn is_protected(&self, at: BlockPos) -> bool;
    /// The name the gathering rules judge: like `block`, but leaves a player placed are
    /// reported as [`crate::survival::run::protect::PLAYER_LEAVES`].
    fn natural_name(&self, at: BlockPos) -> Option<&'static str> {
        self.block(at)
    }
    /// Whether the bot itself put the block at `at` there.
    fn placed_by_me(&self, at: BlockPos) -> bool;
    /// Walk away from danger: like `walk`, but nothing may hold it up.
    fn escape(&mut self, route: &[Cell]) -> Result<()> {
        self.walk(route)
    }
    /// Where dropped stacks of `item` lie nearby.
    fn drops(&self, item: &str) -> Vec<Vec3>;
    /// No ground path toward `goal` (a lava sea, a ravine): bridge the gap in line with it
    /// (`moves::live::cross_gap` with the Nether rules: no water clutch, the shield up while a
    /// ghast is in sight, a rail on the lava side when the blocks allow). `Ok(false)`: this body
    /// cannot bridge, so the caller reports the dead end as before.
    fn cross_gap(&mut self, _goal: Cell) -> Result<bool> {
        Ok(false)
    }
    /// Mobs in sight as (entity type id, distance); bodies that cannot see mobs report none.
    fn mobs_near(&self) -> Vec<(i32, f64)> {
        Vec::new()
    }
    /// The names of the armor worn (piglins calm down for a golden piece).
    fn worn(&self) -> Vec<&'static str> {
        Vec::new()
    }
    /// Called between short stretches of a walk: answer what flies at the bot (a ghast's
    /// fireball: shield up, or a sidestep). Bodies that cannot see mobs do nothing.
    fn watch_threats(&mut self) -> Result<()> {
        Ok(())
    }
}

impl View for Hands {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        self.block_name(p)
    }

    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        ChunkView { tables: self.client.ver.tables, chunks: &self.client.chunks }.fluid_level(p)
    }
}

impl NetherBody for Hands {
    fn cell(&self) -> Cell {
        Hands::cell(self)
    }

    fn count(&self, item: &str) -> i32 {
        self.count_of(item)
    }

    fn walk(&mut self, route: &[Cell]) -> Result<()> {
        let (Some(&start), Some(&end)) = (route.first(), route.last()) else { return Ok(()) };
        if route.len() > 1 {
            let centre = cell_feet(start);
            self.client.walk_to(centre.x, centre.z)?;
            self.client.walk_cells(route)?;
            self.apply();
            self.alive()?;
        }
        if Hands::cell(self) != end {
            return fail(format!("the walk ended at {:?} instead of {end:?}", Hands::cell(self)));
        }
        Ok(())
    }

    fn sneak(&mut self, on: bool) -> Result<()> {
        self.client.set_sneak(on)?;
        self.apply();
        self.alive()
    }

    fn creep_to(&mut self, point: Vec3) -> Result<()> {
        self.client.walk_to(point.x, point.z)?;
        self.apply();
        self.alive()?;
        if self.client.feet.horiz_dist(point) > 0.1 {
            return fail("could not move along the bridge");
        }
        Ok(())
    }

    fn place(&mut self, item: &str, at: BlockPos) -> Result<()> {
        self.place_block(item, at)
    }

    fn place_against(&mut self, item: &str, support: BlockPos, face: Face) -> Result<()> {
        let at = support.offset(face);
        let Some(aim) = face_aim_from(&*self, self.client.feet, support, face) else {
            return fail(format!("cannot see the {face:?} face of {support:?}"));
        };
        let before = self.count_of(item);
        self.equip(item)?;
        self.look(aim)?;
        self.client.use_item_on(support, face, cursor(support, aim))?;
        if !self.wait(Duration::from_secs(3), |h| h.block_name(at) == Some(item) && h.count_of(item) < before)? {
            return fail(format!("the server did not place {item} at {at:?}"));
        }
        self.placed.insert(at);
        Ok(())
    }

    fn dig(&mut self, at: BlockPos) -> Result<()> {
        self.dig_block(at).map(|_| ())
    }

    fn use_on(&mut self, item: &str, block: BlockPos, face: Face, aim: Vec3) -> Result<()> {
        self.equip(item)?;
        self.look(aim)?;
        self.client.use_item_on(block, face, cursor(block, aim))?;
        self.idle(Duration::from_millis(300))
    }

    fn use_bucket(&mut self, item: &str, aim: Vec3) -> Result<()> {
        self.equip(item)?;
        let before = self.count_of(item);
        self.look(aim)?;
        self.client.seq += 1;
        let b = use_item_packet(self.client.seq, self.client.yaw, self.client.pitch);
        self.client.conn.send(ids::SB_USE_ITEM, b.as_slice())?;
        if !self.wait(Duration::from_secs(3), |h| h.count_of(item) < before)? {
            return fail(format!("the server did not use the {item}"));
        }
        Ok(())
    }

    fn wait_block(&mut self, at: BlockPos, done: &dyn Fn(&str) -> bool, ticks: u32) -> Result<bool> {
        for _ in 0..ticks {
            if self.block_name(at).is_some_and(done) {
                return Ok(true);
            }
            self.tick()?;
        }
        Ok(self.block_name(at).is_some_and(done))
    }

    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos> {
        self.find_blocks(names, 32, limit)
    }

    fn is_protected(&self, at: BlockPos) -> bool {
        self.protected.contains(&at) || self.placed.contains(&at)
    }

    fn placed_by_me(&self, at: BlockPos) -> bool {
        self.placed.contains(&at)
    }

    fn natural_name(&self, at: BlockPos) -> Option<&'static str> {
        crate::survival::run::body::Body::block(self, at)
    }

    fn drops(&self, item: &str) -> Vec<Vec3> {
        let Ok(id) = self.item_id(item) else { return Vec::new() };
        let near = self.drops.near(self.client.feet, 8.0, &[id]);
        near.iter().filter_map(|e| self.drops.items.get(e).map(|d| d.pos)).collect()
    }

    fn cross_gap(&mut self, goal: Cell) -> Result<bool> {
        let here = Hands::cell(self);
        let Some(route) = wet_line(&*self, here, goal) else { return Ok(false) };
        // dry stretches on foot, each wet pair by swimming (the far shore ends the route)
        let mut from = 0;
        for i in 0..route.len() - 1 {
            if !(wet_cell(&*self, route[i]) || wet_cell(&*self, route[i + 1])) {
                continue;
            }
            if from < i {
                self.client.walk_cells(&route[from..=i])?;
            }
            self.client.swim_to(cell_feet(route[i + 1]))?;
            self.apply();
            self.alive()?;
            from = i + 1;
        }
        if from < route.len() - 1 {
            self.client.walk_cells(&route[from..])?;
        }
        self.apply();
        self.alive()?;
        Ok(Hands::cell(self) != here)
    }
}

fn wet_cell(v: &dyn View, c: Cell) -> bool {
    v.block(BlockPos::new(c.0, c.1, c.2)) == Some("water")
}

/// A walk straight toward `goal` through water: one feet cell per block along the longer axis,
/// the floor followed up or down by a step. Ends on the first dry cell past the water. `None`
/// when the line has no water, no dry ground past it, or more than 16 water blocks.
pub fn wet_line(v: &dyn View, here: Cell, goal: Cell) -> Option<Vec<Cell>> {
    let (dx, dz) = (f64::from(goal.0 - here.0), f64::from(goal.2 - here.2));
    let n = dx.abs().max(dz.abs());
    if n < 1.0 {
        return None;
    }
    let stand = |(x, y, z): Cell| {
        let at = |yy: i32| v.block(BlockPos::new(x, yy, z));
        let passable = |n: Option<&str>| n.is_some_and(crate::survival::act::terrain::is_passable);
        let solid = |n: Option<&str>| n.is_some_and(|n| n != "water" && n != "lava" && !crate::survival::act::terrain::is_passable(n));
        let head_open = |n: Option<&str>| n == Some("water") || passable(n);
        match at(y) {
            Some("water") => head_open(at(y + 1)) && (at(y - 1) == Some("water") || solid(at(y - 1))),
            feet => passable(feet) && head_open(at(y + 1)) && solid(at(y - 1)),
        }
    };
    let mut route = vec![here];
    let mut wet = 0;
    for k in 1..=(n.min(48.0) as i32) {
        let (x, z) = (here.0 + (dx * f64::from(k) / n).round() as i32, here.2 + (dz * f64::from(k) / n).round() as i32);
        let y0 = route.last()?.1;
        let c = [0, 1, -1, 2, -2].iter().map(|d| (x, y0 + d, z)).find(|&c| stand(c))?;
        if c == *route.last()? {
            continue;
        }
        if wet_cell(v, c) {
            wet += 1;
            if wet > 16 {
                return None;
            }
        } else if wet > 0 {
            route.push(c);
            return Some(route);
        }
        route.push(c);
    }
    None
}

#[cfg(test)]
mod wet_tests {
    use super::*;

    /// Stone below everything; sand at y 63 except water on x 3..=7 (a 5-wide gap); air above.
    struct Beach;

    impl View for Beach {
        fn block(&self, p: BlockPos) -> Option<&'static str> {
            Some(match (p.y, p.x) {
                (y, _) if y <= 62 => "stone",
                (63, 3..=7) => "water",
                (63, _) => "sand",
                _ => "air",
            })
        }

        fn fluid_level(&self, _: BlockPos) -> Option<u8> {
            None
        }
    }

    #[test]
    fn wet_line_swims_the_five_block_gap_to_the_far_shore() {
        let route = wet_line(&Beach, (0, 64, 0), (20, 64, 0)).expect("a way across the water");
        assert!(route.iter().any(|c| c.1 == 63 && (3..=7).contains(&c.0)), "{route:?}");
        assert_eq!(route.last().copied(), Some((8, 64, 0)), "{route:?}");
    }
}
