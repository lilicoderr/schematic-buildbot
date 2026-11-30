//! The one interface another job runner (the gather/build pipeline) needs: given the survival
//! plan, say what the Nether part is and do it. Nothing here calls into that runner.

use super::dimension::Dim;
use super::live::Traveller;
use super::materials::{readiness, trip, Readiness, Trip};
use super::travel::Guard;
use crate::survival::act::error::{fail, Result};
use crate::survival::act::tables::nutrition;
use crate::survival::plan::{SurvivalPlan, TaskId};

pub trait NetherStage {
    /// The Nether tasks of the plan; empty `gathers` means no trip is needed.
    fn nether_trip(&self, plan: &SurvivalPlan) -> Trip {
        trip(plan)
    }

    /// What is missing before going in.
    fn nether_readiness(&self, trip: &Trip) -> Readiness;

    /// Do the gathering of `trip` while in the Nether, calling `guard` before each task.
    /// Returns the finished task ids with the blocks broken for each.
    fn run_nether_trip(&mut self, trip: &Trip, guard: &mut Guard) -> Result<Vec<(TaskId, u32)>>;
}

impl NetherStage for Traveller {
    fn nether_readiness(&self, trip: &Trip) -> Readiness {
        let hands = &self.fighter.hands;
        let food: i32 = hands.inv.player.slots.iter().skip(9).flatten().filter(|s| nutrition(hands.item_name(s.item)).is_some()).map(|s| s.count).sum();
        readiness(trip, &|item| hands.count_of(item), food)
    }

    fn run_nether_trip(&mut self, trip: &Trip, guard: &mut Guard) -> Result<Vec<(TaskId, u32)>> {
        if self.dim != Dim::Nether {
            return fail("cross into the Nether first");
        }
        let mut done = Vec::new();
        for g in &trip.gathers {
            guard(&mut self.fighter)?;
            done.push((g.task, self.gather(g)?));
        }
        Ok(done)
    }
}
