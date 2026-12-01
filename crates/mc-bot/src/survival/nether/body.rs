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
    /// Water too wide to bridge: row a boat over it toward `goal` (day only, see
    /// [`lake_ahead`]). `Ok(true)`: the bot moved; `Ok(false)`: no boat is made here.
    fn row_over(&mut self, _goal: Cell) -> Result<bool> {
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

    fn row_over(&mut self, goal: Cell) -> Result<bool> {
        let here = Hands::cell(self);
        // no boat at night (mobs on the shore and the water), none for water a bridge could do
        if Hands::is_night(self) || lake_ahead(&*self, here, goal).is_none_or(|w| w < ROW_WIDTH) {
            return Ok(false);
        }
        // a boat needs water within its reach to launch from; without it the dead end stands
        let near_water = (-2..=2).any(|dx| (-2..=2).any(|dz| self.block_name(BlockPos::new(here.0 + dx, here.1 - 1, here.2 + dz)) == Some("water")));
        if !near_water {
            return Ok(false);
        }
        match Hands::row_across(self, goal.0, goal.2) {
            Ok(()) => {}
            // no boat to be had (planks, a table): the journey reports its dead end as before
            Err(e) if ["no planks", "no crafting table"].iter().any(|w| e.to_string().contains(w)) => return Ok(false),
            Err(e) => return Err(e),
        }
        // the trip ends on the shore; a head still under water is brought up first (never more than 40 blocks)
        let at = Hands::cell(self);
        if self.block_name(BlockPos::new(at.0, at.1 + 1, at.2)) == Some("water") {
            Hands::come_up(self)?;
        }
        Ok(Hands::cell(self) != here)
    }
}

/// Boats row over water at least this wide; narrower water is walked round or bridged.
pub const ROW_WIDTH: u32 = 30;

/// Water on the straight line from `here` toward `goal`, counted up to the first dry cell past
/// it (`None` where the line runs into blocks not loaded yet). Looks 256 blocks along at most.
pub fn lake_ahead(v: &dyn View, here: Cell, goal: Cell) -> Option<u32> {
    let (dx, dz) = (goal.0 - here.0, goal.2 - here.2);
    let n = dx.abs().max(dz.abs()).min(256);
    let mut wet = 0;
    for k in 1..=n {
        let (x, z) = (here.0 + dx * k / n, here.2 + dz * k / n);
        let mut top = None;
        for y in (here.1 - 2..=here.1 + 1).rev() {
            match v.block(BlockPos::new(x, y, z))? {
                "air" => {}
                name => {
                    top = Some(name);
                    break;
                }
            }
        }
        match top {
            Some("water") => wet += 1,
            Some(_) if wet > 0 => return Some(wet),
            _ => {}
        }
    }
    Some(wet)
}
