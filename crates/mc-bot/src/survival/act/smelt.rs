//! Smelting in a furnace: load input and fuel, wait for the output, take it.

use super::click::Click;
use super::error::{fail, Result};
use super::ids::MENU_FURNACE;
use super::session::Hands;
use crate::world::BlockPos;
use std::time::Duration;

const INPUT: usize = 0;
const FUEL: usize = 1;
const OUTPUT: usize = 2;
/// A furnace needs 200 ticks per item; wait twice that per item for a slow server.
const PER_ITEM: Duration = Duration::from_secs(20);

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
        let before = self.inv.count(out_id);
        self.open_container(furnace, MENU_FURNACE)?;
        let result = self.run_furnace(job, out_id);
        self.close_container()?;
        result?;
        Ok(self.inv.count(out_id) - before)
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
        self.distribute(input, &[INPUT], job.count)?;
        self.distribute(fuel, &[FUEL], job.fuel_count)?;
        let want = job.count;
        let ready = |h: &Hands| h.inv.window().slots.get(OUTPUT).and_then(|s| *s).is_some_and(|s| s.item == out_id && s.count >= want);
        if !self.wait(PER_ITEM * want as u32, ready)? {
            let [burn, _, cook, total] = self.inv.window().data;
            return fail(format!("{} did not finish (burn {burn}, progress {cook}/{total})", job.output));
        }
        self.click(OUTPUT, Click::Shift)
    }
}
