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
use std::time::Duration;

const LONGEST_FIGHT: Duration = Duration::from_secs(90);

pub struct CombatGuard;

impl Guard<Fighter> for CombatGuard {
    fn watch(&mut self, fighter: &mut Fighter) -> Res<bool> {
        fighter.sense();
        let feet = fighter.hands.client.feet;
        if !fighter.tracker.mobs().iter().any(|m| m.pos.dist(feet) < ENGAGE) {
            return Ok(false);
        }
        let report = fighter.fight(LONGEST_FIGHT);
        let report = sorted(&fighter.hands, report)?;
        match report.outcome {
            Outcome::Died => Err(Fail::Died),
            _ => Ok(true),
        }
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
