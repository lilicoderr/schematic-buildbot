//! One gather task: pick up, mine the cheapest source in sight, otherwise look further.

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::explore::{mining_level, Explorer};
use crate::survival::plan::data::Data;
use crate::survival::plan::tools::can_harvest;
use std::collections::HashSet;
use std::time::Instant;

/// Explore rounds without one more item before the task is given up.
const PATIENCE: u32 = 120;
/// Rounds one gather task may take at all; the runner then plans again or gives up.
const MAX_ROUNDS: u32 = 1500;
pub(super) const DROPS: f64 = 7.0;
/// A chest is arranged while there is still room to gather its wood.
const FULL_AT: usize = 4;

#[derive(Debug, Clone)]
pub struct Quarry<'a> {
    /// The names that count toward the goal (and are picked up).
    pub items: Vec<&'a str>,
    pub blocks: Vec<&'a str>,
    /// Stop once this many are carried.
    pub total: u32,
    /// The blocks drop nothing without the right tool.
    pub needs_tool: bool,
}

/// Whether the bot stepped forward: its cell changed and the server did not take the step back.
/// Live R23/R25: the watchdog saw the bot's own cell change while the server put it back at the
/// same spot again and again, so "walked" was counted as progress for minutes.
pub(super) fn stepped_forward(from: crate::nav::Cell, to: crate::nav::Cell, corrections_before: u32, corrections_now: u32) -> bool {
    from != to && corrections_now == corrections_before
}

impl<B: Body> Run<B> {
    fn tally(&self, quarry: &Quarry) -> u32 {
        quarry.items.iter().map(|i| self.body.count(i)).sum()
    }

    /// Whether a carried tool (or the bare hand) gets drops from one of the blocks.
    fn equipped_for(&self, blocks: &[&str]) -> bool {
        let tools = self.body.carried().tools;
        blocks.iter().any(|b| {
            let Some(facts) = Data::get().blocks.get(*b) else { return true };
            can_harvest(b, facts, None) || tools.iter().any(|t| can_harvest(b, facts, Some(&t.0)))
        })
    }

    /// A stalled gather leaves its spot: one walk in a new search direction (the explorer's next
    /// waypoint). A walk that cannot be made is no error here; the task is given back as soft.
    /// Escalation (owner's rule, never idle): the first stall walks on; the second turns the search
    /// direction; a third and later ones relocate several waypoints away. A gain resets the level.
    pub(super) fn leave_stalled_spot(&mut self, explorer: &mut Explorer) -> Res<()> {
        self.stall_level += 1;
        match self.stall_level {
            1 => {}
            2 => {
                explorer.turn_back();
                explorer.waypoint += 1;
            }
            _ => explorer.waypoint += 4,
        }
        match self.explore_surface(explorer) {
            Ok(()) | Err(Fail::Soft(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    pub fn gather(&mut self, quarry: &Quarry, explorer: &mut Explorer) -> Res<()> {
        let mut banned = HashSet::new();
        self.dig_ok.clear();
        self.sign_ok.clear();
        let mut idle = 0;
        let mut misses = 0;
        let mut searching = false;
        let mut best = self.tally(quarry);
        let mut last_progress = Instant::now();
        let mut last_feet = self.body.feet();
        let mut last_corrections = self.body.corrections();
        // where the bot was at the last progress: the "before" of a stall capture
        let mut progress_cell = last_feet;
        let item = quarry.items.first().copied().unwrap_or("?");
        for round in 0.. {
            if self.tally(quarry) >= quarry.total {
                break;
            }
            if round >= MAX_ROUNDS {
                return soft(format!("gathering {item} took too many rounds"));
            }
            #[cfg(test)]
            self.say(format!("LOOK round {round} start {}", super::mock::LOOKS.with(std::cell::Cell::get)));
            self.upkeep()?;
            #[cfg(test)]
            self.say(format!("LOOK after upkeep {}", super::mock::LOOKS.with(std::cell::Cell::get)));
            if super::care::surface_work(&quarry.blocks) && self.underground() {
                self.say("going up to the surface first");
                self.surface_first()?;
            }
            if self.body.free_slots() <= if self.squeeze { 0 } else { FULL_AT } {
                return soft("inventory full");
            }
            if quarry.needs_tool && !self.equipped_for(&quarry.blocks) {
                return soft("the tool is gone");
            }
            match self.body.collect(&quarry.items, DROPS) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
            let have = self.tally(quarry);
            if have > best {
                self.stall_level = 0;
                (best, idle, misses) = (have, 0, 0);
                last_progress = Instant::now();
                progress_cell = self.body.feet();
                if have >= quarry.total {
                    break;
                }
            }
            // the stall watchdog: progress is an item gained or a step the server kept. A step the
            // server took back (a correction) is no progress: the bot walks and stays where it was.
            // Without progress for the limit, the task says why and gives up (upkeep ran above)
            let (here, corrections) = (self.body.feet(), self.body.corrections());
            if stepped_forward(last_feet, here, last_corrections, corrections) {
                last_progress = Instant::now();
                progress_cell = here;
            }
            (last_feet, last_corrections) = (here, corrections);
            if last_progress.elapsed() > self.no_progress_limit {
                let secs = self.no_progress_limit.as_secs();
                self.say(format!("{item}: no item gained and no step taken for {secs} s: moving on"));
                self.body.dump_stall(&format!("gather {item}: no progress for {secs} s"), progress_cell, &quarry.blocks);
                // the plan changes with the stall: a walk in a new direction, so the task is not asked
                // again from the same spot (live R16: the same stall came back for minutes)
                self.leave_stalled_spot(explorer)?;
                return soft(format!("no progress on {item} for {secs} s"));
            }
            idle += 1;
            if idle > PATIENCE {
                return soft(format!("no more {item} to be had ({have}/{})", quarry.total));
            }
            #[cfg(test)]
            self.say(format!("LOOK before mine {}", super::mock::LOOKS.with(std::cell::Cell::get)));
            match if misses < 6 { self.mine_one(quarry, &mut banned) } else { Ok(false) } {
                Ok(true) => continue,
                Ok(false) => {
                    // said once per task: the search is then by walking and digging, not by a target
                    if !searching {
                        searching = true;
                        self.say(format!("{item}: none in sight, searching"));
                    }
                }
                Err(Fail::Soft(why)) => {
                    misses += 1;
                    self.say(format!("{item}: {why}"));
                    continue;
                }
                Err(e) => return Err(e),
            }
            misses = 0;
            match quarry.blocks.iter().find_map(|b| mining_level(b)) {
                Some(level) => match self.explore_underground(explorer, level) {
                    Err(Fail::Soft(_)) => self.explore_surface(explorer)?,
                    other => other?,
                },
                None => {
                    let wood = quarry.blocks.iter().any(|b| b.ends_with("_log"));
                    if !(wood && self.follow_wood_hint(explorer)?) {
                        self.explore_surface(explorer)?;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::stepped_forward;

    #[test]
    fn a_step_the_server_took_back_is_no_progress() {
        assert!(stepped_forward((1, 2, 3), (2, 2, 3), 5, 5), "a step the server kept");
        assert!(!stepped_forward((1, 2, 3), (2, 2, 3), 5, 6), "the server put the bot back: no progress");
        assert!(!stepped_forward((1, 2, 3), (1, 2, 3), 5, 5), "no step taken");
    }
}
