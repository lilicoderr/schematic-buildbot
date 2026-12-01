//! Sleeping through the night in a bed (Overworld only; a bed explodes elsewhere). The bot lays
//! a bed on the floor next to it, lies in it, and when the night is skipped it breaks the bed
//! and takes it back. A refusal (monsters near, or no skip in the bound) gets it up and takes the
//! bed back, and the shelter logic goes on. **Not live-tested.**

use super::body::{Body, Fail, Res};
use super::ctx::Run;
use super::ground::{carries, passable};
use crate::survival::combat::bed_live::COLOURS;
use crate::survival::nether::dimension::Dim;
use crate::world::BlockPos;

/// Time of day in which the server lets a bot lie down (vanilla: about 12542 to 23459).
pub const SLEEPABLE: std::ops::Range<i64> = 12_542..23_459;
/// Rests while in bed before the bot gives up on the skip: twenty slices of half a second (about
/// ten seconds). Each slice checks for damage and for a mob close, and gets the bot up at once.
const WAIT_SLICES: u32 = 20;
const WAIT_SLICE_MILLIS: u64 = 500;
/// Hostiles this close: no bed is laid, and none is lain in, until they are gone.
const HOSTILE_RANGE: f64 = 8.0;
const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// Whether `time` (ticks, any day) is a time at which a bed can be used.
pub fn sleepable(time: i64) -> bool {
    SLEEPABLE.contains(&time.rem_euclid(24_000))
}

impl<B: Body> Run<B> {
    /// The name of a carried bed of any colour.
    pub(super) fn carried_bed(&self) -> Option<String> {
        COLOURS.iter().map(|c| format!("{c}_bed")).find(|n| self.body.count(n) > 0)
    }

    /// A hostile mob within [`HOSTILE_RANGE`] of the bot: the server refuses the sleep then.
    fn hostile_close(&self) -> bool {
        self.body.hostiles_near(self.body.feet(), HOSTILE_RANGE) > 0
    }

    /// A foot cell next to the bot and a head cell beside it, both free, on a floor.
    fn bed_spot(&self) -> Option<(BlockPos, (i32, i32))> {
        let f = self.body.feet();
        let free = |p: BlockPos| self.body.block(p).is_some_and(passable);
        let floor = |p: BlockPos| self.body.block(p.below()).is_some_and(carries);
        SIDES.iter().find_map(|&d| {
            let foot = BlockPos::new(f.0 + d.0, f.1, f.2 + d.1);
            SIDES.iter().find_map(|&t| {
                let head = BlockPos::new(foot.x + t.0, foot.y, foot.z + t.1);
                let clear = t != (-d.0, -d.1) && free(foot) && free(head) && floor(foot) && floor(head);
                clear.then_some((foot, t))
            })
        })
    }

    /// Lay a bed, sleep in it through the night, and take it back. `Ok(true)` when the night was
    /// skipped (morning came); `Ok(false)` when there is no bed or no sleep (the caller shelters).
    pub(super) fn sleep_through(&mut self) -> Res<bool> {
        let mut cells = None;
        let result = self.sleep_through_at(&mut cells);
        // a death or a lost connection ends the attempt: the bed cells are remembered so that a
        // later session (or the gather code, which leaves placed blocks alone) can deal with them
        if let (Err(Fail::Died | Fail::Lost(_)), Some((foot, head))) = (&result, cells) {
            self.state.placed.insert((foot.x, foot.y, foot.z));
            self.state.placed.insert((head.x, head.y, head.z));
        }
        result
    }

    fn sleep_through_at(&mut self, cells: &mut Option<(BlockPos, BlockPos)>) -> Res<bool> {
        if self.body.dimension() != Some(Dim::Overworld) {
            return Ok(false);
        }
        let Some(time) = self.body.day_time() else { return Ok(false) };
        if !sleepable(time) {
            return Ok(false);
        }
        // monsters close: no bed now, and this night's attempt is not used up (a later call may try)
        if self.hostile_close() {
            self.say("monsters close: no bed now, sheltering");
            return Ok(false);
        }
        // only a sleepable night counts as this night's bed attempt
        self.bed_tried = Some(time.div_euclid(24_000));
        let Some(item) = self.carried_bed() else { return Ok(false) };
        let Some((foot, toward)) = self.bed_spot() else {
            self.say("no two free cells on a floor for a bed here");
            return Ok(false);
        };
        let head = BlockPos::new(foot.x + toward.0, foot.y, foot.z + toward.1);
        *cells = Some((foot, head));
        match self.body.place_bed(&item, foot, toward) {
            Ok(()) => {}
            Err(Fail::Soft(why)) => {
                self.say(format!("bed not placed: {why}"));
                return Ok(false);
            }
            Err(e) => return Err(e),
        }
        let morning = match self.lie_in(foot) {
            Ok(morning) => morning,
            Err(Fail::Soft(why)) => {
                self.say(format!("no sleep in the bed: {why}"));
                false
            }
            Err(e) => return Err(e),
        };
        if morning {
            self.say("the night is skipped in the bed");
        } else {
            self.say("the bed did not skip the night: getting up, taking it back");
            match self.body.wake_up() {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        // breaking one half takes the other (vanilla drops one bed): the second only if still there
        for p in [foot, head] {
            if !self.body.block(p).is_some_and(|n| n.ends_with("_bed")) {
                continue;
            }
            match self.body.dig(p) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        match self.body.collect(&[item.as_str()], 6.0) {
            Ok(()) | Err(Fail::Soft(_)) => {}
            Err(e) => return Err(e),
        }
        Ok(morning)
    }

    /// Click the bed and wait the bound for the morning. `Ok(true)` when the time shows day.
    /// Not lain down with a mob close (`Soft`: the caller gets up and shelters); in bed, a hit or
    /// a mob close gets the bot up at once (`Ok(false)`), so the guard and upkeep act outside.
    fn lie_in(&mut self, foot: BlockPos) -> Res<bool> {
        if self.hostile_close() {
            return Err(Fail::Soft("monsters close: not lying down".into()));
        }
        self.body.sleep_in_bed(foot)?;
        let start = self.body.health();
        for _ in 0..WAIT_SLICES {
            self.body.rest(WAIT_SLICE_MILLIS)?;
            if self.body.day_time().is_some_and(|t| !sleepable(t)) {
                return Ok(true);
            }
            if self.body.health() < start || self.hostile_close() {
                self.say("hit or monsters close in the bed: getting up");
                return Ok(false);
            }
        }
        Ok(false)
    }
}
