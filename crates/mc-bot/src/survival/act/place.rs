//! Placing a block from the inventory, and opening a container block.

use super::error::{fail, Result};
use super::session::Hands;
use super::terrain::{is_passable, visible_on};
use super::walk::{eye_of, SURVIVAL_REACH};
use crate::nav::cell_feet;
use crate::world::{eye_to_box, BlockPos, Face, Vec3};
use std::time::Duration;

/// Blocks that open a screen when clicked without sneaking.
fn is_interactive(name: &str) -> bool {
    matches!(name, "crafting_table" | "furnace" | "blast_furnace" | "smoker" | "chest" | "trapped_chest" | "barrel" | "anvil")
        || name.ends_with("_door") || name.ends_with("shulker_box") || name.ends_with("_button") || name.ends_with("_bed")
}

/// The cursor of a click: the clicked point relative to the block's corner.
pub fn cursor(block: BlockPos, point: Vec3) -> (f32, f32, f32) {
    let part = |p: f64, b: i32| (p - f64::from(b)).clamp(0.0, 1.0) as f32;
    (part(point.x, block.x), part(point.y, block.y), part(point.z, block.z))
}

impl Hands {
    /// Whether the body of the standing bot overlaps the cell `p`.
    fn in_body(&self, p: BlockPos) -> bool {
        let f = self.client.feet;
        let over = |v: f64, c: i32| v + 0.3 > f64::from(c) && v - 0.3 < f64::from(c) + 1.0;
        over(f.x, p.x) && over(f.z, p.z) && f.y + 1.8 > f64::from(p.y) && f.y < f64::from(p.y) + 1.0
    }

    /// A solid neighbour of `at` and the face of it to click, reachable from where the bot stands.
    fn support_for(&self, at: BlockPos) -> Option<(BlockPos, Face, Vec3)> {
        const SIDES: [Face; 6] = [Face::Down, Face::North, Face::South, Face::West, Face::East, Face::Up];
        SIDES.into_iter().find_map(|side| {
            let support = at.offset(side);
            if !self.is_solid(support) || self.block_name(support).is_none() {
                return None;
            }
            // the face of the support that points at `at`, and it must be seen from here
            let face = side.opposite();
            if eye_to_box(self.client.feet, support) > SURVIVAL_REACH {
                return None;
            }
            let point = visible_on(&|p| self.is_solid(p), eye_of(self.client.feet), support, face)?;
            Some((support, face, point))
        })
    }

    /// Place one `item` (a block with the same name) into the free cell `at`.
    pub fn place_block(&mut self, item: &str, at: BlockPos) -> Result<()> {
        self.place_block_within(item, at, Duration::from_secs(3))
    }

    /// [`Hands::place_block`] that gives the server only `limit` to confirm: in a fight every
    /// second spent waiting is a second of standing still under fire.
    pub fn place_block_within(&mut self, item: &str, at: BlockPos, limit: Duration) -> Result<()> {
        self.idle(Duration::from_millis(60))?;
        if !self.block_name(at).is_some_and(is_passable) {
            return fail(format!("{at:?} is not free"));
        }
        if self.in_body(at) {
            return fail("the bot stands where the block should go");
        }
        let Some((support, face, point)) = self.support_for(at) else {
            return fail(format!("no visible face in reach to place {item} at {at:?}"));
        };
        self.equip(item)?;
        let before = self.count_of(item);
        self.look(point)?;
        let sneak = self.block_name(support).is_some_and(is_interactive);
        if sneak {
            self.client.set_sneak(true)?;
        }
        self.client.use_item_on(support, face, cursor(support, point))?;
        let done = self.wait(limit, |h| h.block_name(at) == Some(item) && h.count_of(item) < before)?;
        if sneak {
            self.client.set_sneak(false)?;
        }
        self.apply();
        if !done {
            return fail(format!("the server did not place {item} at {at:?} (now {:?})", self.block_name(at)));
        }
        self.placed.insert(at);
        Ok(())
    }

    /// Place `item` into `at` from the top of a jump: the bot rises, its eye sees the top face of a
    /// wall below `at`, and it clicks there. `at` must be the neighbour column at feet + 2, so the
    /// jumping box never enters it. The bot lands again on its own cell afterwards.
    pub fn place_block_jumping(&mut self, item: &str, at: BlockPos) -> Result<()> {
        self.idle(Duration::from_millis(60))?;
        let cell = self.cell();
        let base = self.client.feet;
        let apex = base.y + crate::motion::JUMP_ARC[crate::motion::JUMP_ARC.len() - 1];
        let jump_feet = Vec3::new(base.x, apex, base.z);
        let apex_eye = eye_of(jump_feet);
        if (at.x - cell.0).abs() + (at.z - cell.2).abs() != 1 || at.y != cell.1 + 2 {
            return fail(format!("{at:?} is not the neighbour column at feet + 2 of {cell:?}"));
        }
        if !self.block_name(at).is_some_and(is_passable) {
            return fail(format!("{at:?} is not free"));
        }
        // the jumping box (0.6 wide, 1.8 high) must stay out of the cell
        let hits = |v: f64, c: i32| v + 0.3 > f64::from(c) && v - 0.3 < f64::from(c) + 1.0;
        if hits(jump_feet.x, at.x) && hits(jump_feet.z, at.z) && jump_feet.y + 1.8 > f64::from(at.y) && jump_feet.y < f64::from(at.y) + 1.0 {
            return fail(format!("the jump would put the bot into {at:?}"));
        }
        let found = [Face::Down, Face::North, Face::South, Face::West, Face::East, Face::Up].into_iter().find_map(|side| {
            let support = at.offset(side);
            if !self.is_solid(support) || self.block_name(support).is_none() || eye_to_box(jump_feet, support) > SURVIVAL_REACH {
                return None;
            }
            let face = side.opposite();
            visible_on(&|p| self.is_solid(p), apex_eye, support, face).map(|point| (support, face, point))
        });
        let Some((support, face, point)) = found else {
            return fail(format!("no face in sight from the top of a jump at {at:?}"));
        };
        self.equip(item)?;
        let before = self.count_of(item);
        for rise in crate::motion::JUMP_ARC {
            self.client.feet.y = base.y + rise;
            self.client.send_pos_look(false)?;
            self.tick()?;
        }
        let (yaw, pitch) = crate::world::look_at(apex_eye, point);
        self.client.yaw = yaw;
        self.client.pitch = pitch;
        self.client.send_pos_look(false)?;
        self.client.use_item_on(support, face, cursor(support, point))?;
        let done = self.wait(Duration::from_secs(2), |h| h.block_name(at) == Some(item) && h.count_of(item) < before)?;
        // land on the own cell
        self.client.feet.y = base.y;
        self.client.send_pos_look(true)?;
        self.tick()?;
        self.apply();
        if !done {
            return fail(format!("the server did not place {item} at {at:?} from a jump"));
        }
        self.placed.insert(at);
        Ok(())
    }

    /// Place `item` on the ground somewhere next to the bot; returns where.
    pub fn place_nearby(&mut self, item: &str) -> Result<BlockPos> {
        self.settle()?;
        let (x, y, z) = self.cell();
        let around = |grounded: bool| -> Vec<BlockPos> {
            (-3..=3)
                .flat_map(|dx| (-3..=3).flat_map(move |dz| (-1..=1).map(move |dy| BlockPos::new(x + dx, y + dy, z + dz))))
                .filter(|p| self.block_name(*p).is_some_and(is_passable) && !self.in_body(*p))
                .filter(|p| !grounded || self.is_solid(p.below()))
                .filter(|p| self.support_for(*p).is_some())
                .collect()
        };
        // on the ground if possible; in a tunnel or on stairs, against any solid face
        let mut spots = around(true);
        if spots.is_empty() {
            spots = around(false);
        }
        // two blocks away on the same level is the most comfortable spot
        let feet = cell_feet((x, y, z));
        spots.sort_by_key(|p| ((feet.horiz_dist(p.center()) - 2.0).abs() * 10.0) as i32 + 15 * (p.y - y).abs());
        let mut last = None;
        for spot in spots.into_iter().take(4) {
            match self.place_block(item, spot) {
                Ok(()) => return Ok(spot),
                Err(e) => last = Some(e),
            }
            self.alive()?;
        }
        match last {
            Some(e) => Err(e),
            None => fail(format!("no free spot next to the bot for {item}")),
        }
    }

    /// Right-click the container at `pos` and wait for its screen of type `menu`.
    pub fn open_container(&mut self, pos: BlockPos, menu: i32) -> Result<()> {
        self.open_menu(pos, &[menu]).map(drop)
    }

    /// Like [`Hands::open_container`] for any of the screen types in `menus`; returns which.
    pub fn open_menu(&mut self, pos: BlockPos, menus: &[i32]) -> Result<i32> {
        if self.inv.open.is_some() {
            self.close_container()?;
        }
        if self.sight_from(self.client.feet, pos).is_none() && !self.approach(pos)? {
            return fail(format!("cannot get next to the container at {pos:?}"));
        }
        let Some((face, point)) = self.sight_from(self.client.feet, pos) else {
            return fail(format!("the container at {pos:?} is hidden"));
        };
        self.look(point)?;
        self.opened = None;
        self.client.use_item_on(pos, face, cursor(pos, point))?;
        let filled = |h: &Hands| h.opened.is_some() && h.inv.open.as_ref().is_some_and(|w| !w.slots.is_empty());
        if !self.wait(Duration::from_secs(4), filled)? {
            return fail(format!("no screen opened for the container at {pos:?}"));
        }
        match self.opened {
            Some((_, m)) if menus.contains(&m) => Ok(m),
            other => {
                self.close_container()?;
                fail(format!("expected a menu of type {menus:?}, the server opened {other:?}"))
            }
        }
    }
}
