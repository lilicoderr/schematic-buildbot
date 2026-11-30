//! A whole encounter, and getting the items back after dying.

use super::fighter::{Fighter, Stats};
use super::view::Decision;
use crate::nav::{cell_feet, feet_cell};
use crate::survival::act::error::Result;
use crate::world::Vec3;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No mob left in range.
    Won,
    Died,
    /// Alive, walled in.
    Walled,
    /// Alive when time ran out, mobs still around.
    TimeUp,
}

/// Quiet ticks after which the fight counts as over.
const QUIET: u32 = 60;

pub struct Report {
    pub outcome: Outcome,
    pub stats: Stats,
    pub health: f32,
    pub death: Option<Vec3>,
}

impl Fighter {
    /// Fight until nothing is left, the bot dies or `limit` passes.
    pub fn fight(&mut self, limit: Duration) -> Result<Report> {
        let end = Instant::now() + limit;
        // a second bound next to the clock, for a decision that returns without taking a tick
        let mut turns = limit.as_millis() / 25 + 200;
        let mut quiet = 0;
        let mut seen = false;
        let outcome = loop {
            self.sense();
            if self.tracker.died {
                break Outcome::Died;
            }
            self.tell_team();
            turns = turns.saturating_sub(1);
            match self.clutch_if_falling() {
                Ok(true) => continue,
                Ok(false) => {}
                Err(_) if self.tracker.died => break Outcome::Died,
                Err(e) => return Err(e),
            }
            if Instant::now() >= end || turns == 0 {
                break if self.stats.walled_in { Outcome::Walled } else { Outcome::TimeUp };
            }
            let clock = Instant::now();
            let decision = self.think();
            let spent = clock.elapsed();
            self.slowest = self.slowest.max(spent);
            if spent > Duration::from_millis(25) {
                // behind schedule the tick reads a single packet: give the connection a full tick
                self.hands.tick()?;
                self.hands.tick()?;
            }
            let done = decision == Decision::Done;
            seen |= !done;
            quiet = if done { quiet + 1 } else { 0 };
            if seen && quiet >= QUIET {
                break Outcome::Won;
            }
            if let Err(e) = self.execute(decision) {
                if self.tracker.died || self.hands.client.kicked.as_deref().is_some_and(|k| k == "died" || k == "사망") {
                    break Outcome::Died;
                }
                return Err(e);
            }
        };
        if outcome == Outcome::Won {
            // hook: block_tactics takes its own blocks down again
            let _ = self.clean_up_blocks();
            // hook: supply_live picks the arrows up again
            self.recover_arrows();
        }
        if outcome != Outcome::Died {
            self.lower_shield()?;
        }
        let death = (outcome == Outcome::Died).then_some(self.body.feet);
        let health = if outcome == Outcome::Died { 0.0 } else { self.hands.vitals.health };
        Ok(Report { outcome, stats: self.stats.clone(), health, death })
    }

    /// After a death: respawn, and if no mob waits there, walk back and pick the items up.
    /// Returns how many stacks of drops were collected.
    pub fn recover(&mut self, death: Vec3) -> Result<i32> {
        self.hands.client.kicked = None;
        self.hands.client.chunks.clear();
        self.tracker.forget_all();
        self.memory = Default::default();
        (self.blocking, self.sprinting) = (false, false);
        if !self.hands.client.respawn(3, Duration::from_secs(8))? {
            return Err(std::io::Error::other("the server did not respawn the bot"));
        }
        self.hands.idle(Duration::from_millis(2000))?;
        self.hands.client.land()?;
        self.sense();
        if self.tracker.mobs().iter().any(|m| m.pos.dist(death) < 16.0) {
            return Ok(0);
        }
        let goal = feet_cell(death);
        let near = move |_: &crate::survival::act::Hands, c: crate::nav::Cell| cell_feet(c).dist(cell_feet(goal)) < 2.5;
        if !self.hands.walk_to_goal(&near)? {
            return Ok(0);
        }
        self.hands.collect(&[], 8.0, Duration::from_secs(15))
    }
}
