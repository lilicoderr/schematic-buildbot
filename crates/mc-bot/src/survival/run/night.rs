//! The night policy: a bot with little armor does not walk the surface in the dark. Before dusk
//! it digs into a hillside (a 1x2 tunnel closed behind it) or, on flat ground, walls and roofs
//! itself in, eats, and waits for dawn. Also used right after a respawn at night.

use super::body::{soft, Body, Fail, Res};
use super::care::{shelter_wanted, DAWN, DUSK_MARGIN, IDLE_ROUNDS_LEAVE, NIGHT_ARMOR, PEEK_HEALTH, PEEK_RANGE};
use super::ctx::{Run, SCAFFOLD};
use super::ground::{carries, falls, liquid, passable};
use super::runner::Outcome;
use std::collections::BTreeMap;
use std::time::Instant;
use super::safety::safe_to_dig;
use super::vein;
use crate::nav::Cell;
use crate::survival::nether::dimension::Dim;
use crate::world::BlockPos;

const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// Rests of two seconds before the wait is given up (a night is about 290 of them).
const WAIT_ROUNDS: u32 = 600;
/// Work rounds and rests together: the loop always ends.
const MAX_TURNS: u32 = 4000;
/// Blocks a free-standing hut takes: 4 sides at two heights, two on top.
const HUT_BLOCKS: u32 = 10;
/// A hut of two cells: 6 sides at two heights, three on top, and the door.
const WIDE_HUT_BLOCKS: u32 = 15;
/// Overhead reach of the night's pocket check (the same reach as the torch check's `underground`).
const SKY: i32 = 10;

/// A made shelter: the cells of its door and the way the ground rises (where a tunnel may go on).
pub(super) struct Shelter {
    pub door: [BlockPos; 2],
    pub dir: Option<(i32, i32)>,
    /// A staircase underground: the cells stood in, surface first. Its door is closed from inside
    /// and is dug open again before the climb at dawn.
    pub stairs: Option<Vec<Cell>>,
}

/// Steps of a staircase shelter: two or three below the surface.
const STAIR_STEPS: usize = 3;
/// Plan B: the staircase is at least three blocks down (shorter ones are not dug; the hillside or
/// the hut is the fallback).
const STAIR_MIN: usize = 3;
/// Blocks carried before dusk: a hut takes [`HUT_BLOCKS`], so the spare stock is that many.
pub const SPARE_BLOCKS: u32 = HUT_BLOCKS;
/// From this time of day (ticks, dusk is 12000) the spare blocks are gathered, not waited for.
pub const PREP_FROM: i64 = 9_000;
/// Soft blocks a bot may dig for a shelter from the ground around it (dirt, grass, stone).
const SOFT_DIG: [&str; 3] = ["dirt", "grass_block", "stone"];
/// Passes over the cells around the bot when gathering soft blocks (each pass may open new ones).
const GATHER_PASSES: u32 = 4;
/// Skeletons this close (in blocks, per axis) are walled off when the bot is out at night.
const SKELETON_REACH: i32 = 16;

impl<B: Body> Run<B> {
    fn block_count(&self) -> u32 {
        let inv = self.body.carried();
        SCAFFOLD.iter().filter_map(|s| inv.items.get(*s)).sum()
    }

    fn solid_cell(&self, c: Cell) -> bool {
        self.body.block(BlockPos::new(c.0, c.1, c.2)).is_some_and(|n| !passable(n) && !liquid(n) && !falls(n))
    }

    /// A real pocket for the night policy: solid on all four sides at feet and head height and
    /// solid cover overhead. One block overhead on open ground is not one (the bot still needs its
    /// shelter); `underground()` is only the torch check and is not used here.
    pub(super) fn enclosed(&self) -> bool {
        let f = self.body.feet();
        let sides = SIDES.iter().all(|&(dx, dz)| (0..2).all(|dy| self.solid_cell((f.0 + dx, f.1 + dy, f.2 + dz))));
        sides && (2..=SKY).any(|d| self.solid_cell((f.0, f.1 + d, f.2)))
    }

    /// A side where the ground rises: `depth` cells to dig (two high), solid roof, end and sides
    /// around them.
    fn hillside(&self, f: Cell, depth: i32) -> Option<(i32, i32)> {
        SIDES.iter().copied().find(|&(dx, dz)| {
            let at = |k: i32, dy: i32| (f.0 + dx * k, f.1 + dy, f.2 + dz * k);
            let floor = (1..=depth).all(|k| self.body.block(BlockPos::new(f.0 + dx * k, f.1 - 1, f.2 + dz * k)).is_some_and(carries));
            let diggable = |c: Cell| self.body.block(BlockPos::new(c.0, c.1, c.2)).is_some_and(|n| !passable(n) && super::ground::natural(n) && !n.ends_with("_log"));
            let flanks = [(-dz, dx), (dz, -dx)].iter().all(|&(px, pz)| (1..=depth).all(|k| (0..2).all(|dy| self.solid_cell((f.0 + dx * k + px, f.1 + dy, f.2 + dz * k + pz)))));
            let dug = (1..=depth).all(|k| diggable(at(k, 0)) && diggable(at(k, 1)) && self.solid_cell(at(k, 2)));
            floor && dug && self.solid_cell(at(depth + 1, 0)) && self.solid_cell(at(depth + 1, 1)) && flanks
        })
    }

    fn dig_into_hill(&mut self, (dx, dz): (i32, i32), depth: i32) -> Res<[BlockPos; 2]> {
        let f = self.body.feet();
        for k in 1..=depth {
            for dy in 0..2 {
                self.body.dig(BlockPos::new(f.0 + dx * k, f.1 + dy, f.2 + dz * k))?;
            }
        }
        self.body.step((f.0 + dx, f.1, f.2 + dz))?;
        self.body.wall_off(f)?;
        Ok([BlockPos::new(f.0, f.1, f.2), BlockPos::new(f.0, f.1 + 1, f.2)])
    }

    /// Four walls at foot and head height, then the roof laid on top of a wall first. With a
    /// torch to place the hut is one cell longer (the torch needs a free spot to stand in).
    pub(super) fn build_hut(&mut self) -> Res<Shelter> {
        if self.body.count("torch") > 0 && self.block_count() >= WIDE_HUT_BLOCKS {
            return self.build_wide_hut();
        }
        if self.block_count() < HUT_BLOCKS {
            return soft("not enough blocks for a hut");
        }
        let f = self.body.feet();
        for (dx, dz) in SIDES {
            self.body.wall_off((f.0 + dx * 2, f.1, f.2 + dz * 2))?;
        }
        let item = SCAFFOLD.iter().copied().find(|s| self.body.count(s) > 0).ok_or_else(|| Fail::Soft("no block".into()))?;
        // the cell over the bot first: its underside is in sight from the floor, and it is what
        // hides the cell beside it (leaves in both are cleared in that order)
        self.clear_leaves(BlockPos::new(f.0, f.1 + 2, f.2))?;
        self.clear_leaves(BlockPos::new(f.0 + 1, f.1 + 2, f.2))?;
        // the east cell on top is placed from a jump (the roof above the bot cannot be seen from
        // the floor); the roof above the bot then sits against that block's west side face
        self.body.place_jump_at(item, BlockPos::new(f.0 + 1, f.1 + 2, f.2))?;
        self.place_own(item, BlockPos::new(f.0, f.1 + 2, f.2))?;
        Ok(Shelter { door: [BlockPos::new(f.0 + 1, f.1, f.2), BlockPos::new(f.0 + 1, f.1 + 1, f.2)], dir: None, stairs: None })
    }

    /// Leaves in a roof cell are broken first: a block cannot be put into leaves (a forest's
    /// canopy over the bot is where a hut's roof goes).
    fn clear_leaves(&mut self, p: BlockPos) -> Res<()> {
        if self.body.block(p).is_some_and(|n| n.ends_with("_leaves")) {
            self.body.dig(p)?;
        }
        Ok(())
    }

    /// The hut of two cells (west to east): walls round both, the east wall is the door.
    fn build_wide_hut(&mut self) -> Res<Shelter> {
        let f = self.body.feet();
        let e = (f.0 + 1, f.1, f.2);
        for (dx, dz) in [(-1, 0), (0, 1), (0, -1)] {
            self.body.wall_off((f.0 + dx * 2, f.1, f.2 + dz * 2))?;
        }
        self.body.step(e)?;
        for (dx, dz) in [(1, 0), (0, 1), (0, -1)] {
            self.body.wall_off((e.0 + dx * 2, e.1, e.2 + dz * 2))?;
        }
        let item = SCAFFOLD.iter().copied().find(|s| self.body.count(s) > 0).ok_or_else(|| Fail::Soft("no block".into()))?;
        // the far roof cell is placed from a jump next to the east standing cell; the middle one
        // from there against that block; the last one from the west cell, against the middle one
        self.clear_leaves(BlockPos::new(e.0 + 1, f.1 + 2, f.2))?;
        self.body.place_jump_at(item, BlockPos::new(e.0 + 1, f.1 + 2, f.2))?;
        self.clear_leaves(BlockPos::new(e.0, f.1 + 2, f.2))?;
        self.place_own(item, BlockPos::new(e.0, f.1 + 2, f.2))?;
        self.body.step(f)?;
        self.clear_leaves(BlockPos::new(f.0, f.1 + 2, f.2))?;
        self.place_own(item, BlockPos::new(f.0, f.1 + 2, f.2))?;
        Ok(Shelter { door: [BlockPos::new(e.0 + 1, f.1, f.2), BlockPos::new(e.0 + 1, f.1 + 1, f.2)], dir: Some((1, 0)), stairs: None })
    }

    /// [`Run::dig_in`] with or without the staircase down (the endermen cover builds a hut on
    /// the spot rather than walking down a stair).
    pub(super) fn dig_in_with(&mut self, stairs: bool) -> Res<Shelter> {
        let shelter = self.dig_in_inner(stairs);
        // the walls and the roof of the shelter are the bot's own blocks, whatever way they went in
        self.sync_placed();
        shelter
    }

    fn dig_in_inner(&mut self, stairs: bool) -> Res<Shelter> {
        let f = self.body.feet();
        let depths: &[i32] = if self.body.count("torch") > 0 { &[2, 1] } else { &[1] };
        for &depth in depths {
            let Some(side) = self.hillside(f, depth) else { continue };
            if self.block_count() < 2 {
                break;
            }
            match self.dig_into_hill(side, depth) {
                Ok(door) => return Ok(Shelter { door, dir: Some(side), stairs: None }),
                Err(Fail::Soft(_)) => break,
                Err(e) => return Err(e),
            }
        }
        if stairs {
            // no hut after a refused staircase: the hut's live checks failed (0 of 5), so the night
            // is tried again later, from another spot (see `shelter_retry_due`)
            match self.dig_stairs() {
                Ok(shelter) => return Ok(shelter),
                Err(Fail::Soft(why)) if !self.hut_ok => {
                    self.say(format!("no staircase down here ({why}): no hut is built"));
                    return soft(format!("no staircase here: {why}"));
                }
                Err(Fail::Soft(why)) => self.say(format!("no staircase down here ({why}): a hut instead")),
                Err(e) => return Err(e),
            }
        }
        // a hut needs its blocks in the bag: a few more soft ones are dug from the ground first
        if self.block_count() < HUT_BLOCKS {
            let got = match self.gather_soft(HUT_BLOCKS) {
                Ok(got) => got,
                Err(e) => {
                    if std::env::var_os("SURVIVAL_DIAG").is_some() {
                        self.say(format!("DIAG soft blocks for a hut stopped at {:?}: {e}", self.body.feet()));
                    }
                    return Err(e);
                }
            };
            self.say(format!("dug {got} soft blocks for a hut"));
        }
        match self.build_hut() {
            Ok(shelter) => Ok(shelter),
            Err(Fail::Soft(why)) => {
                self.say(format!("no hut here ({why}): standing sealed on a column instead"));
                self.stand_in_place()
            }
            Err(e) => Err(e),
        }
    }

    /// Whether a failed shelter is tried again: the bot stands somewhere else, or a hut's worth of
    /// blocks (`HUT_BLOCKS`) is carried, or more blocks than when it failed.
    pub(super) fn shelter_retry_due(&self) -> bool {
        match self.shelter_spot {
            None => true,
            Some((at, blocks)) => at != self.body.feet() || self.block_count() >= HUT_BLOCKS || self.block_count() > blocks,
        }
    }

    /// Outside at night with no shelter: a skeleton in sight gets a block put between it and the bot
    /// (its arrows need a clear line), and the bot does not stand in the open with it aimed.
    fn shield_from_skeleton(&mut self) -> Res<()> {
        let feet = self.body.feet();
        let near = self.body.foes().into_iter().filter(|f| f.skeleton).min_by_key(|f| (f.at.0 - feet.0).pow(2) + (f.at.2 - feet.2).pow(2));
        let Some(foe) = near else { return Ok(()) };
        if (foe.at.0 - feet.0).abs().max((foe.at.2 - feet.2).abs()) > SKELETON_REACH {
            return Ok(());
        }
        match self.body.wall_off(foe.at) {
            Ok(()) => {
                self.say("a skeleton in sight: a block put between it and me");
                Ok(())
            }
            Err(Fail::Soft(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// No hut or stair fits: stand on a column of two blocks, capped above the head, and wall the
    /// sides with whatever blocks are left. Needs three blocks (two under, one on top). Also what
    /// keeps the bot off the open surface at night when it carries too few for anything else.
    fn stand_in_place(&mut self) -> Res<Shelter> {
        let item = SCAFFOLD.iter().copied().find(|s| self.body.count(s) > 0).ok_or_else(|| Fail::Soft("no block to stand in".into()))?;
        if self.block_count() < 3 {
            return soft(format!("not enough blocks to stand sealed: {} of 3", self.block_count()));
        }
        // the two pillar blocks are the bot's own (recorded where each one stood)
        for _ in 0..2 {
            let under = self.body.feet();
            self.body.pillar(item)?;
            self.record_placed((under.0, under.1, under.2));
        }
        let top = self.body.feet();
        // the walls first: the cap is then placed from a jump beside the column, against the top
        // face of the wall there, and the cap over the head from the column against its side
        for (dx, dz) in SIDES {
            if self.block_count() == 0 {
                break;
            }
            match self.body.wall_off((top.0 + dx, top.1, top.2 + dz)) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let cap = BlockPos::new(top.0, top.1 + 2, top.2);
        let beside = BlockPos::new(top.0 + 1, top.1 + 2, top.2);
        self.clear_leaves(beside)?;
        self.body.place_jump_at(item, beside)?;
        self.clear_leaves(cap)?;
        self.place_own(item, cap)?;
        self.say(format!("standing sealed on a column at {top:?}"));
        Ok(Shelter { door: [cap, BlockPos::new(top.0, top.1 + 1, top.2)], dir: None, stairs: None })
    }

    /// Soft blocks (dirt, grass, stone) dug from the cells within two of the bot, on the sides at
    /// floor, feet and head level (never the cell under the feet), until `want` are carried or none
    /// is safe to take. Each one is picked up at once. Returns how many came into the bag.
    pub(super) fn gather_soft(&mut self, want: u32) -> Res<u32> {
        let start = self.block_count();
        let rules = self.rules();
        // stone drops only when dug with a pickaxe; without one it would be gone for nothing
        let pick = self.body.carried().tools.iter().any(|t| t.0.ends_with("_pickaxe"));
        for _ in 0..GATHER_PASSES {
            let before = self.block_count();
            if before >= want {
                break;
            }
            let f = self.body.feet();
            let cells: Vec<BlockPos> = SIDES
                .iter()
                .flat_map(|&(dx, dz)| (1..=2).flat_map(move |k| (-1..2).map(move |dy| BlockPos::new(f.0 + dx * k, f.1 + dy, f.2 + dz * k))))
                .collect();
            let mut dug_at_feet = Vec::new();
            for p in cells {
                if self.block_count() >= want {
                    break;
                }
                let Some(name) = self.body.block(p) else { continue };
                if !SOFT_DIG.contains(&name) || (name == "stone" && !pick) || !self.body.can_reach(p) {
                    continue;
                }
                let body = &self.body;
                if !safe_to_dig(&|q| body.block(q), &rules, p) || !super::safety::no_lava_near(&|q| body.block(q), (p.x, p.y, p.z)) {
                    continue;
                }
                match self.body.dig(p) {
                    Ok(()) => self.forget_placed(p),
                    Err(Fail::Soft(_)) => continue,
                    Err(e) => return Err(e),
                }
                if (f.1 - 1..=f.1).contains(&p.y) {
                    dug_at_feet.push(p);
                }
                self.pick_up_drops()?;
            }
            if self.block_count() >= want || self.block_count() == before {
                break;
            }
            // a pass opened cells at feet level: walk into one, and the next pass reaches further
            if let Some(&into) = dug_at_feet.iter().find(|c| (c.x - f.0).abs() + (c.z - f.2).abs() == 1) {
                match self.body.step((into.x, into.y, into.z)) {
                    Ok(()) => {}
                    Err(Fail::Soft(_)) => break,
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(self.block_count().saturating_sub(start))
    }

    /// The spare blocks of a shelter are kept in the bag: from [`PREP_FROM`] on (late afternoon,
    /// through the night), and from the start of the day when the early order runs (the reserve of
    /// placeable blocks). Soft blocks beside the bot are dug first; with none, stone is mined by
    /// walking to it (a nested run with the prepare step off). Not in the Nether or the End.
    pub(super) fn prepare_blocks(&mut self) -> Res<()> {
        if matches!(self.body.dimension(), Some(Dim::Nether | Dim::End)) {
            return Ok(());
        }
        if self.block_count() >= SPARE_BLOCKS {
            return Ok(());
        }
        if !self.prepare {
            let Some(time) = self.body.day_time() else { return Ok(()) };
            if !(PREP_FROM..DAWN).contains(&time.rem_euclid(24000)) {
                return Ok(());
            }
        }
        let got = self.gather_soft(SPARE_BLOCKS)?;
        let pick = self.body.carried().tools.iter().any(|t| t.0.ends_with("_pickaxe"));
        if self.block_count() < SPARE_BLOCKS && pick {
            let need = SPARE_BLOCKS - self.block_count();
            let was = std::mem::replace(&mut self.prepare, false);
            let outcome = self.run(&BTreeMap::from([("cobblestone".to_string(), need)]));
            self.prepare = was;
            match outcome {
                Outcome::Done => {}
                Outcome::Interrupted(why) => return Err(Fail::Lost(why)),
                other => self.say(format!("spare blocks: cobblestone {other:?}")),
            }
        }
        self.say(format!("spare blocks: {} placeable ({got} soft dug)", self.block_count()));
        Ok(())
    }

    /// Walk to the drops within reach and take them (what a dig left behind is a shelter's block).
    fn pick_up_drops(&mut self) -> Res<()> {
        match self.body.collect(&[], 5.0) {
            Ok(()) | Err(Fail::Soft(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Open a shelter's door again (at dawn, or before the climb of a staircase).
    fn open_door(&mut self, door: [BlockPos; 2]) -> Res<()> {
        for p in door {
            match self.body.dig(p) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Flat ground with no bed: a staircase of 2 or 3 steps down (never straight down), its
    /// opening above sealed with a block from inside. Each step is checked first: no lava or
    /// water near, no gravel or sand overhead, solid ground under the new floor (no cave void).
    pub(super) fn dig_stairs(&mut self) -> Res<Shelter> {
        let f = self.body.feet();
        // no block is needed to start: the stair is dug first and its drops seal it (see below)
        for (dx, dz) in SIDES {
            let dir = (dx, dz);
            // plan the whole staircase before the first dig
            let mut cur = f;
            let mut steps = Vec::new();
            for _ in 0..STAIR_STEPS {
                let next = {
                    let body = &self.body;
                    let view = |p: BlockPos| body.block(p);
                    vein::stair_down(&view, cur, dir)
                };
                let Some(next) = next else { break };
                if !self.stair_clear(next) {
                    break;
                }
                steps.push(next);
                cur = next;
            }
            if steps.len() < STAIR_MIN {
                continue;
            }
            let mut trail = vec![f];
            for &to in &steps {
                let rules = self.rules();
                // the cell two above the step too: the body still stands at the higher level while it
                // crosses into this step, and that cell is where its head is (live R13)
                for y in [to.1 + 2, to.1 + 1, to.1] {
                    let p = BlockPos::new(to.0, y, to.2);
                    let body = &self.body;
                    // open air (grass beside the stair, a cave's space) has nothing to break
                    if body.block(p).is_some_and(passable) {
                        continue;
                    }
                    if !safe_to_dig(&|q| body.block(q), &rules, p) {
                        return soft("a block on the stair is not safe to dig");
                    }
                    self.body.dig(p)?;
                }
                if let Err(e) = self.body.step(to) {
                    // the step did not arrive: say what the blocks are, back up to the surface, so the
                    // hut is built from the cell the night began on
                    let blocks: Vec<&str> = [to.1 + 1, to.1, to.1 - 1].iter().map(|&y| self.body.block(BlockPos::new(to.0, y, to.2)).unwrap_or("unknown")).collect();
                    let from = trail.last().copied();
                    let at = self.body.feet();
                    self.say(format!("stair step from {from:?} to {to:?} did not arrive (at {at:?}; {e}); head, foot, floor: {}", blocks.join(" ")));
                    for &c in trail.iter().rev().skip(1) {
                        self.body.step(c)?;
                    }
                    // the first step's cells are open beside the surface: its foot cell is plugged
                    // from here, so that the walls of the hut have a face to be placed against
                    let plug = SCAFFOLD.iter().copied().find(|s| self.body.count(s) > 0);
                    if let (Some(item), Some(&first)) = (plug, steps.first()) {
                        if let Err(pe) = self.place_own(item, BlockPos::new(first.0, first.1, first.2)) {
                            self.say(format!("the stair's first cell not plugged: {pe}"));
                        }
                    }
                    return Err(e);
                }
                trail.push(to);
                self.pick_up_drops()?;
            }
            // the stair's own drops seal it; a few more soft blocks when they fall short
            if SCAFFOLD.iter().all(|s| self.body.count(s) == 0) {
                self.gather_soft(1)?;
            }
            let Some(item) = SCAFFOLD.iter().copied().find(|s| self.body.count(s) > 0) else {
                // nothing to seal with: back up to the surface, so the hut can be tried instead
                for &c in trail.iter().rev().skip(1) {
                    self.body.step(c)?;
                }
                return soft("no block to seal the stair");
            };
            // the seal: the feet cell of the step above the bot, placed from the bot's own step. Its
            // floor is the support (its top face is seen from the bot's eye). Everything around the
            // bot's cells is natural ground, so the bot is sealed in, cap included.
            let up = trail[trail.len() - 2];
            let seal = BlockPos::new(up.0, up.1, up.2);
            if let Err(e) = self.place_own(item, seal) {
                // no face to click from here: back up the stair, so the hut can be tried instead
                for &c in trail.iter().rev().skip(1) {
                    self.body.step(c)?;
                }
                return Err(e);
            }
            // the head cell over the seal was dug so that the body could cross the step: it is
            // closed from a jump on the bot's own cell (its support is the seal's top face). When
            // that fails the seal is dug out again and the bot climbs out: no open stair is kept.
            let over = BlockPos::new(up.0, up.1 + 1, up.2);
            if self.body.block(over).is_some_and(passable) {
                if let Err(e) = self.body.place_jump_at(item, over) {
                    self.say(format!("the cell over the stair's seal is not closed: {e}"));
                    let _ = self.body.dig(seal);
                    for &c in trail.iter().rev().skip(1) {
                        self.body.step(c)?;
                    }
                    return Err(e);
                }
            }
            // the cap is put after that: it would block the jump's sight of the seal's top face
            if let (Some(&last), Some(cap_item)) = (steps.last(), SCAFFOLD.iter().copied().find(|s| self.body.count(s) > 0)) {
                let cap = BlockPos::new(last.0, last.1 + 2, last.2);
                if self.body.block(cap).is_some_and(passable) {
                    if let Err(e) = self.place_own(cap_item, cap) {
                        self.say(format!("the cap over the stair's end is not placed: {e}"));
                        let _ = self.body.dig(over);
                        let _ = self.body.dig(seal);
                        for &c in trail.iter().rev().skip(1) {
                            self.body.step(c)?;
                        }
                        return Err(e);
                    }
                }
            }
            return Ok(Shelter { door: [seal, BlockPos::new(seal.x, seal.y + 1, seal.z)], dir: Some(dir), stairs: Some(trail) });
        }
        soft("no safe staircase from here")
    }

    /// A cell of a planned stair: the ground under it is solid, no liquid, no lava near, nothing
    /// that falls above it.
    fn stair_clear(&self, to: Cell) -> bool {
        let view = |p: BlockPos| self.body.block(p);
        let overhead_ok = (1..=2).all(|k| view(BlockPos::new(to.0, to.1 + k, to.2)).is_some_and(|n| !falls(n) && !liquid(n)));
        overhead_ok && super::safety::no_lava_near(&view, to)
    }

    /// The peek: no hostile within [`PEEK_RANGE`] and the health fit (the shelter may be left).
    pub(super) fn peek_clear(&self) -> bool {
        self.body.health() >= PEEK_HEALTH && self.body.hostiles_near(self.body.feet(), PEEK_RANGE) == 0
    }

    /// Once per night: why the night's shelter step was not taken (a diagnostic line).
    fn note_night_skip(&mut self, why: &str, time: Option<i64>) {
        let night = time.map_or(-1, |t| t.div_euclid(24000));
        if self.night_noted != Some(night) {
            self.night_noted = Some(night);
            self.say(format!("night: no shelter step ({why}), time {time:?}"));
        }
    }

    /// Dusk or night with little armor: shelter and wait for dawn. Called between rounds and
    /// after a respawn. `Ok` also when it cannot (no blocks): the normal loop goes on then.
    pub(super) fn mind_night(&mut self) -> Res<()> {
        // the clock keeps running in the Nether and the End, but there is no night to hide from
        if matches!(self.body.dimension(), Some(Dim::Nether | Dim::End)) {
            return Ok(());
        }
        let Some(time) = self.body.day_time() else { return Ok(()) };
        let armor = self.body.armor_points();
        if !shelter_wanted(time, armor) {
            if (12000 - DUSK_MARGIN..DAWN).contains(&time.rem_euclid(24000)) {
                self.note_night_skip(&format!("armor {armor} from {NIGHT_ARMOR}, or not wanted"), Some(time));
            }
            return Ok(());
        }
        if self.enclosed() {
            self.note_night_skip("enclosed: solid walls and cover within reach", Some(time));
            return Ok(());
        }
        let night = time.div_euclid(24000);
        if self.shelter_failed == Some(night) && !self.shelter_retry_due() {
            return self.shield_from_skeleton();
        }
        // a bed carried at dusk, before it can be slept in: wait for it rather than dig in, so the
        // bed is still tried this night (the bot works on until then)
        if super::early_order::BED_SLEEP
            && self.body.dimension() == Some(Dim::Overworld)
            && time.rem_euclid(24000) < super::night_bed::SLEEPABLE.start
            && self.carried_bed().is_some()
        {
            return Ok(());
        }
        if super::early_order::BED_SLEEP && self.bed_tried != Some(night) && self.sleep_through()? {
            self.say("dawn: slept through the night in a bed");
            return Ok(());
        }
        self.say(format!("dusk (time {}), armor {}: sheltering until dawn", time.rem_euclid(24000), self.body.armor_points()));
        let _ = self.eat_up();
        // SURVIVAL_FORCE_HUT (a live check only): no staircase, so the hut is built and its roof
        // placed from a jump on the server
        let stairs = std::env::var_os("SURVIVAL_FORCE_HUT").is_none();
        let shelter = match self.dig_in_with(stairs) {
            Ok(shelter) => shelter,
            Err(e) => match e {
                Fail::Soft(why) => {
                    self.say(format!("no shelter possible: {why}"));
                    self.shelter_failed = Some(night);
                    self.shelter_spot = Some((self.body.feet(), self.block_count()));
                    return Ok(());
                }
                other => {
                    // not a failed attempt: the night's shelter is over for now, and the reason is said
                    self.say(format!("night shelter stopped: {other}"));
                    return Err(other);
                }
            },
        };
        if std::env::var_os("SURVIVAL_DIAG").is_some() {
            self.say(format!("DIAG shelter door {:?} stairs {} dir {:?} at {:?}", shelter.door, shelter.stairs.is_some(), shelter.dir, self.body.feet()));
        }
        if self.body.count("torch") > 0 {
            if let Ok(p) = self.body.place_nearby("torch") {
                self.state.placed.insert((p.x, p.y, p.z));
            }
        }
        let mut tunnel = super::night_mine::Tunnel::start(self.body.feet(), shelter.dir);
        if let Some(trail) = shelter.stairs.clone() {
            tunnel.set_trail(trail);
        }
        let (mut rests, mut turns, mut idle) = (0, 0, 0);
        while rests < WAIT_ROUNDS && turns < MAX_TURNS {
            turns += 1;
            // first light: the shelter is left once a peek shows no hostile in reach
            let dark = self.body.day_time().is_some_and(|t| shelter_wanted(t, self.body.armor_points()));
            if !dark && self.peek_clear() {
                self.say("first light: the peek is clear, leaving the shelter");
                break;
            }
            self.upkeep()?;
            if self.body.food() <= 14 {
                let _ = self.eat_up();
            }
            // safe work inside the sealed area first; resting only when there is none
            let t0 = Instant::now();
            if self.night_round(&mut tunnel)? {
                self.sealed_work_secs += crate::tick::game_secs(t0.elapsed());
                idle = 0;
                continue;
            }
            // no work: a bounded wait, then the bot leaves early if it may (never idle the whole night)
            idle += 1;
            let armed = super::gear_pick::best_sword(&self.body.carried()).is_some();
            if idle >= IDLE_ROUNDS_LEAVE && self.peek_clear() && super::care::may_go_out(true, armed) {
                self.say("night: no safe work for a while and the peek is clear: leaving early");
                break;
            }
            let t1 = Instant::now();
            self.body.rest(2000)?;
            self.sealed_idle_secs += crate::tick::game_secs(t1.elapsed());
            rests += 1;
        }
        if std::env::var_os("SURVIVAL_DIAG").is_some() {
            self.say(format!("DIAG night loop over: rests {rests} turns {turns} time {:?} at {:?}", self.body.day_time(), self.body.feet()));
        }
        // a staircase's door is opened before the climb (the way up goes through it)
        let stairs = shelter.stairs.is_some();
        if stairs {
            self.open_door(shelter.door)?;
        }
        self.climb_out(&tunnel)?;
        if !stairs {
            self.open_door(shelter.door)?;
        }
        self.say("dawn: back to work");
        Ok(())
    }
}
