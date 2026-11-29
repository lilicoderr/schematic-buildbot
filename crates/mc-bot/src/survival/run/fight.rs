//! The combat layer in the hook: a [`Fighter`] is a [`Body`] (through its hands), and
//! [`CombatGuard`] lets it fight while a hostile mob is near.

use super::body::{Body, CraftJob, Fail, Res, SmeltJob};
use super::guard::Guard;
use super::hands::sorted;
use crate::nav::Cell;
use crate::survival::combat::fighter::Fighter;
use crate::survival::combat::run::Outcome;
use crate::survival::combat::tactics::ENGAGE;
use crate::survival::plan::Inventory;
use crate::world::BlockPos;
use std::collections::HashSet;
use std::time::Duration;

const LONGEST_FIGHT: Duration = Duration::from_secs(30);
/// A mob given up on still counts when it comes this close.
const AT_ARMS_LENGTH: f64 = 4.0;

/// Whether the mobs seen (id, distance) call for a fight.
pub fn engages(seen: &[(i32, f64)], given_up: &HashSet<i32>) -> bool {
    seen.iter().any(|&(id, d)| d < ENGAGE && (d < AT_ARMS_LENGTH || !given_up.contains(&id)))
}

#[derive(Default)]
pub struct CombatGuard {
    /// Mobs a fight could not get at (or get away from the bot): left alone while far.
    given_up: HashSet<i32>,
}

impl CombatGuard {
    /// After a fight that landed no blow and left them there, stop starting fights over these.
    fn give_up_on(&mut self, seen: &[(i32, f64)]) {
        self.given_up.extend(seen.iter().filter(|s| s.1 < ENGAGE).map(|s| s.0));
    }
}

fn seen(fighter: &Fighter) -> Vec<(i32, f64)> {
    let feet = fighter.hands.client.feet;
    fighter.tracker.mobs().iter().map(|m| (m.id(), m.pos.dist(feet))).collect()
}

impl Guard<Fighter> for CombatGuard {
    fn watch(&mut self, fighter: &mut Fighter) -> Res<bool> {
        fighter.sense();
        if !engages(&seen(fighter), &self.given_up) {
            return Ok(false);
        }
        let (swings, kills) = (fighter.stats.swings, fighter.stats.kills);
        let report = fighter.fight(LONGEST_FIGHT);
        let report = sorted(&fighter.hands, report)?;
        if report.outcome == Outcome::Died {
            return Err(Fail::Died);
        }
        let idle = report.stats.swings == swings && report.stats.kills == kills;
        if idle || report.outcome != Outcome::Won {
            self.give_up_on(&seen(fighter));
        }
        Ok(true)
    }
}

#[rustfmt::skip]
impl Body for Fighter {
    fn feet(&self) -> Cell { Body::feet(&self.hands) }
    fn block(&self, p: BlockPos) -> Option<&'static str> { self.hands.block(p) }
    fn carried(&self) -> Inventory { self.hands.carried() }
    fn free_slots(&self) -> usize { self.hands.free_slots() }
    fn food(&self) -> i32 { Body::food(&self.hands) }
    fn step(&mut self, to: Cell) -> Res<()> { self.hands.step(to) }
    fn swim_up(&mut self) -> Res<()> { self.hands.swim_up() }
    fn dig(&mut self, p: BlockPos) -> Res<()> { Body::dig(&mut self.hands, p) }
    fn can_reach(&self, p: BlockPos) -> bool { self.hands.can_reach(p) }
    fn bridge(&mut self, item: &str, floor: BlockPos) -> Res<()> { self.hands.bridge(item, floor) }
    fn pillar(&mut self, item: &str) -> Res<()> { self.hands.pillar(item) }
    fn place_nearby(&mut self, item: &str) -> Res<BlockPos> { Body::place_nearby(&mut self.hands, item) }
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()> { Body::collect(&mut self.hands, items, radius) }
    fn craft(&mut self, job: &CraftJob, table: Option<BlockPos>) -> Res<()> { Body::craft(&mut self.hands, job, table) }
    fn smelt(&mut self, furnace: BlockPos, job: &SmeltJob) -> Res<()> { Body::smelt(&mut self.hands, furnace, job) }
    fn deposit(&mut self, chest: BlockPos, items: &[(String, u32)]) -> Res<Vec<(String, u32)>> { self.hands.deposit(chest, items) }
    fn withdraw(&mut self, chest: BlockPos, item: &str, count: u32) -> Res<u32> { self.hands.withdraw(chest, item, count) }
    fn eat(&mut self) -> Res<()> { Body::eat(&mut self.hands) }
    fn respawn(&mut self) -> Res<()> {
        self.hands.respawn()?;
        self.tracker.forget_all();
        self.memory = Default::default();
        (self.blocking, self.sprinting) = (false, false);
        self.sense();
        Ok(())
    }
    fn rest(&mut self, millis: u64) -> Res<()> { self.hands.rest(millis) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mob_that_cannot_be_got_at_stops_starting_fights() {
        let mut guard = CombatGuard::default();
        let far = [(7, 12.0), (9, 60.0)];
        assert!(engages(&far, &guard.given_up));
        guard.give_up_on(&far);
        assert!(!engages(&far, &guard.given_up));
        assert!(engages(&[(7, 3.0)], &guard.given_up), "up close it is fought again");
        assert!(engages(&[(7, 12.0), (9, 20.0)], &guard.given_up), "another mob still counts");
    }
}
