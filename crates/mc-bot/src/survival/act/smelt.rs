//! Smelting in a furnace: load input and fuel, wait for the output, take it.

use super::click::Click;
use super::error::{fail, Result};
use super::ids::MENU_FURNACE;
use super::session::Hands;
use super::slot::Stack;
use super::tables::max_stack;
use crate::world::BlockPos;
use std::time::Duration;

const INPUT: usize = 0;
const FUEL: usize = 1;
const OUTPUT: usize = 2;
/// A furnace needs 200 ticks per item; wait twice that per item for a slow server.
pub(super) const PER_ITEM: Duration = Duration::from_secs(20);

/// What to smelt: `count` items of `input` into `output`, burning `fuel_count` of `fuel`.
#[derive(Debug, Clone, Copy)]
pub struct Smelt<'a> {
    pub input: &'a str,
    pub count: i32,
    pub fuel: &'a str,
    pub fuel_count: i32,
    pub output: &'a str,
}

impl Hands {
    /// Run `job` in the furnace at `furnace`, standing by it. Returns the items gained.
    pub fn smelt(&mut self, furnace: BlockPos, job: Smelt) -> Result<i32> {
        if !(1..=64).contains(&job.count) || !(1..=64).contains(&job.fuel_count) {
            return fail("smelt counts must be 1..=64");
        }
        for (name, need) in [(job.input, job.count), (job.fuel, job.fuel_count)] {
            if self.count_of(name) < need {
                return fail(format!("need {need} {name}, have {}", self.count_of(name)));
            }
        }
        let out_id = self.item_id(job.output)?;
        if !self.room_for(out_id, job.output, job.count) {
            return fail(format!("the inventory has no room for {} {}", job.count, job.output));
        }
        let before = self.inv.count(out_id);
        self.open_container(furnace, MENU_FURNACE)?;
        let result = self.run_furnace(job, out_id);
        self.close_container()?;
        result?;
        let gained = self.inv.count(out_id) - before;
        if gained < job.count {
            return fail(format!("only {gained} of {} {} reached the inventory", job.count, job.output));
        }
        Ok(gained)
    }

    fn room_for(&self, item: i32, name: &str, count: i32) -> bool {
        let stack = i32::from(max_stack(name));
        let partial = |s: &Option<Stack>| s.map_or(stack, |s| if s.item == item { stack - s.count } else { 0 });
        self.inv.player.slots[9..45].iter().map(partial).sum::<i32>() >= count
    }

    fn run_furnace(&mut self, job: Smelt, out_id: i32) -> Result<()> {
        let (input, fuel) = (self.item_id(job.input)?, self.item_id(job.fuel)?);
        // leftovers of another job would be mixed up with this one
        let w = self.inv.window();
        if w.slots[INPUT].is_some() || w.slots[OUTPUT].is_some_and(|s| s.item != out_id) {
            return fail("the furnace is in use");
        }
        if w.slots[FUEL].is_some_and(|s| s.item != fuel) {
            return fail("the furnace holds other fuel");
        }
        // what was there before is not ours to take
        let own_fuel = w.slots[FUEL].is_none();
        let result = self.load_and_wait(job, (input, fuel), out_id);
        // finished or not, nothing of ours stays behind
        let mut slots = vec![OUTPUT, INPUT];
        if own_fuel {
            slots.push(FUEL);
        }
        let stranded = self.take_back(&slots);
        match (result, stranded) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(e), Ok(())) => Err(e),
            (Ok(()), Err(e)) => Err(e),
            (Err(e), Err(left)) => fail(format!("{e}; and {left}")),
        }
    }

    fn load_and_wait(&mut self, job: Smelt, (input, fuel): (i32, i32), out_id: i32) -> Result<()> {
        self.distribute(input, &[INPUT], job.count)?;
        self.distribute(fuel, &[FUEL], job.fuel_count)?;
        let want = job.count;
        let ready = |h: &Hands| h.inv.window().slots.get(OUTPUT).and_then(|s| *s).is_some_and(|s| s.item == out_id && s.count >= want);
        if !self.wait(self.smelt_limit * want as u32, ready)? {
            let [burn, _, cook, total] = self.inv.window().data;
            return fail(format!("{} did not finish (burn {burn}, progress {cook}/{total})", job.output));
        }
        Ok(())
    }

    /// Shift the furnace's `slots` back into the inventory; an error names what stayed.
    fn take_back(&mut self, slots: &[usize]) -> Result<()> {
        // a cursor stack left by a failed load goes back first
        if let Some(free) = self.inv.carried.and(self.inv.window().storage().find(|&i| self.inv.window().slots[i].is_none())) {
            self.click(free, Click::Left)?;
        }
        let mut stuck = Vec::new();
        for &slot in slots {
            if self.inv.window().slots[slot].is_some() {
                self.click(slot, Click::Shift)?;
            }
            if let Some(s) = self.inv.window().slots[slot] {
                stuck.push(format!("{} x{} (slot {slot})", self.item_name(s.item), s.count));
            }
        }
        if stuck.is_empty() {
            Ok(())
        } else {
            fail(format!("the inventory is full, left in the furnace: {}", stuck.join(", ")))
        }
    }
}
