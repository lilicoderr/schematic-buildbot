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
        if Hands::row_across(self, goal.0, goal.2).is_err() {
            return boat_failed(self.alive(), Hands::cell(self) != here);
        }
        // the trip ends on the shore; a head still under water is brought up first (never more than 40
        // blocks). If it stays under, the legs replan from here: `moved` is true, so travel goes on.
        let at = Hands::cell(self);
        if self.block_name(BlockPos::new(at.0, at.1 + 1, at.2)) == Some("water") {
            Hands::come_up(self)?;
        }
        Ok(Hands::cell(self) != here)
    }
}

/// The widest water (in blocks) that [`wet_line`] swims across; the boat takes everything wider.
pub const SWIM_WIDTH: u32 = 16;

/// Boats row over water at least this wide; narrower water is swum (see [`SWIM_WIDTH`]).
pub const ROW_WIDTH: u32 = SWIM_WIDTH + 1;

/// What a failed boat trip means for the journey. A dead or disconnected bot is an error; any
/// other failure (no planks, no water to launch from, knocked out of the boat) leaves the dead
/// end to be reported as before. `moved`: the bot may have got part way, so the legs go on.
fn boat_failed(alive: Result<()>, moved: bool) -> Result<bool> {
    alive.map(|()| moved)
}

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

fn wet_cell(v: &dyn View, c: Cell) -> bool {
    v.block(BlockPos::new(c.0, c.1, c.2)) == Some("water")
}

/// A walk straight toward `goal` through water: one feet cell per block along the longer axis,
/// the floor followed up or down by a step. Ends on the first dry cell past the water. `None`
/// when the line has no water, no dry ground past it, or more than [`SWIM_WIDTH`] water blocks.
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
            if wet > SWIM_WIDTH as i32 {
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

    /// Stone below, sand at y 63 with `.0` water blocks from x 3 on, air above.
    struct Strip(i32);

    impl View for Strip {
        fn block(&self, p: BlockPos) -> Option<&'static str> {
            Some(match (p.y, p.x) {
                (y, _) if y <= 62 => "stone",
                (63, x) if (3..3 + self.0).contains(&x) => "water",
                (63, _) => "sand",
                _ => "air",
            })
        }

        fn fluid_level(&self, _: BlockPos) -> Option<u8> {
            None
        }
    }

    #[test]
    fn every_water_width_is_swum_or_rowed_and_never_both() {
        for width in 1..=40 {
            let view = Strip(width);
            let swim = wet_line(&view, (0, 64, 0), (60, 64, 0)).is_some();
            let row = lake_ahead(&view, (0, 64, 0), (60, 64, 0)).is_some_and(|w| w >= ROW_WIDTH);
            assert!(swim != row, "width {width}: swim {swim}, row {row}");
        }
    }

    #[test]
    fn a_failed_boat_trip_is_a_dead_end_unless_the_bot_is_gone() {
        assert!(matches!(boat_failed(Ok(()), false), Ok(false)));
        assert!(matches!(boat_failed(Ok(()), true), Ok(true)));
        assert!(boat_failed(fail::<()>("disconnected: kicked"), false).is_err());
    }
}
