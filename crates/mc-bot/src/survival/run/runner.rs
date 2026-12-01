//! The loop: plan from what is carried and stored, do the first task, plan again. Planning
//! anew each time is what handles broken tools, lost items, lucky finds and restarts.

use super::body::{Body, Fail, Res};
use super::ctx::Run;
use super::explore::Explorer;
use super::replan::{kind, leftover};
use super::task::{needed, next_task_with, stations_wanted};
use super::wood::Woods;
use crate::survival::nether::dimension::Dim;
use std::collections::BTreeMap;

/// Failures of the same task before the bot moves elsewhere, and before it gives up.
const MOVE_ON: u32 = 3;
const GIVE_UP: u32 = 8;
/// Searches for a food animal that finds none before that food is left out of the goal.
const PREY_TRIES: u32 = 6;
const MAX_ROUNDS: u32 = 5000;

/// Whether a task's failure counts toward giving up on it. A food hunt with no such animal near is
/// not a stuck bot: it searches farther, and the run goes on (the time bound ends the run). Other
/// hunts (a bed's wool) still end, so the order moves on.
pub fn counts_toward_give_up(why: &str) -> bool {
    const FOOD: [&str; 5] = ["beef", "porkchop", "mutton", "chicken", "rabbit"];
    let missing_food = why.starts_with("no ") && why.contains(" left to hunt for ") && FOOD.iter().any(|f| why.ends_with(f));
    !missing_food
}

/// Lost connections a run resumes from its state file before it ends (a multiplayer server may
/// drop the bot; each resume is a new join, so the count is bounded).
pub const MAX_RECONNECTS: u32 = 3;

/// Whether an interrupted run goes on from the state file on a new connection: the connection
/// was lost (a socket, frame or disconnect error), not the time limit, a death or a stop of the
/// run, and fewer than [`MAX_RECONNECTS`] were used (`used`).
pub fn should_reconnect(why: &str, used: u32) -> bool {
    if used >= MAX_RECONNECTS {
        return false;
    }
    const ENDS: [&str; 4] = ["time limit", "died", "사망", "stopped: "];
    if ENDS.iter().any(|s| why.contains(s)) {
        return false;
    }
    const LOST: [&str; 9] = ["connection", "disconnected", "corrupt deflate", "frame", "reset", "broken pipe", "end of file", "timed out", "refused"];
    LOST.iter().any(|s| why.contains(s))
}

#[cfg(test)]
mod give_up_tests {
    use super::counts_toward_give_up;

    /// Live R11: "no cow left to hunt for beef" ended the whole run as stuck at 28 minutes. A
    /// species that is not near is not a stuck bot: the hunt searches farther and the run goes on.
    #[test]
    fn a_missing_species_does_not_end_the_run() {
        assert!(!counts_toward_give_up("no cow left to hunt for beef"));
        assert!(!counts_toward_give_up("no sheep/pig/chicken left to hunt for porkchop"));
        assert!(counts_toward_give_up("the path to the stone is blocked"));
        // a bed's wool is not food: the order moves on as before
        assert!(counts_toward_give_up("no sheep left to hunt for a bed"));
        assert!(counts_toward_give_up("no shelter possible: no block"));
    }
}
/// Rests of two seconds waited for dusk when only monsters are left to hunt (about a day).
const MAX_DAY_WAITS: u32 = 400;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Every material is carried or in the bot's chests.
    Done,
    /// What is left needs a person (or another dimension).
    NeedsPerson(Vec<String>),
    Stuck(String),
    /// Stopped with the state saved: connection lost, time limit or stop request.
    Interrupted(String),
    /// A dragon-run stage whose module has not landed yet (see `survival::dragon`).
    NotImplemented(String),
}

impl<B: Body> Run<B> {
    pub fn run(&mut self, wanted: &BTreeMap<String, u32>) -> Outcome {
        self.woods = Woods::for_wanted(wanted);
        self.wanted.clone_from(wanted);
        match self.rounds(wanted) {
            Ok(outcome) => outcome,
            Err(e) => {
                self.state.save();
                Outcome::Interrupted(e.to_string())
            }
        }
    }

    /// Mining happens only armed (see `care::may_descend_to`): when the plan digs for anything
    /// and no sword is carried, a wooden one is made before the rest.
    pub(super) fn sword_first(&mut self, wanted: &BTreeMap<String, u32>, tries: &mut u32) -> Res<()> {
        use crate::survival::plan::Action;
        // a wanted stone sword is made after the dig it serves, so it does not count; the wooden
        // sword's own run digs nothing and must not start this check again
        if super::gear_pick::best_sword(&self.body.carried()).is_some() || wanted.keys().all(|k| k == "wooden_sword") {
            return Ok(());
        }
        // no oak to cut in the Nether or the End; unarmed at night the bot keeps to its shelter
        if matches!(self.body.dimension(), Some(Dim::Nether | Dim::End)) || !super::care::may_go_out(self.body.is_night(), false) {
            return Ok(());
        }
        let digs = self.current_plan(wanted).tasks.iter().any(|t| {
            matches!(&t.action, Action::Gather { blocks, .. } if blocks.iter().any(|b| super::explore::mining_level(b).is_some()))
        });
        if !digs || *tries >= 3 {
            return Ok(());
        }
        *tries += 1;
        let sword = BTreeMap::from([("wooden_sword".to_string(), 1)]);
        match self.rounds(&sword)? {
            Outcome::Interrupted(why) => Err(Fail::Lost(why)),
            _ => Ok(()),
        }
    }

    fn rounds(&mut self, wanted: &BTreeMap<String, u32>) -> Res<Outcome> {
        let mut explorer = Explorer::default();
        let mut failures: BTreeMap<String, u32> = BTreeMap::new();
        let mut prey_misses: BTreeMap<String, u32> = BTreeMap::new();
        self.recover_drops()?;
        let mut last = String::new();
        let mut sword_tries = 0;
        let mut day_waits = 0;
        let mut last_left: Vec<String> = Vec::new();
        for _ in 0..MAX_ROUNDS {
            self.heartbeat();
            self.state.save();
            match self.mind_health() {
                Err(Fail::Died) => {
                    self.recover()?;
                    continue;
                }
                Err(Fail::Soft(_)) => {}
                other => other?,
            }
            match self.mind_night() {
                Err(Fail::Died) => {
                    self.recover()?;
                    continue;
                }
                Err(Fail::Soft(_)) => {}
                other => other?,
            }
            if self.prepare {
                match self.prepare_blocks() {
                    Err(Fail::Died) => {
                        self.recover()?;
                        continue;
                    }
                    Err(Fail::Soft(_)) => {}
                    other => other?,
                }
            }
            match self.sword_first(wanted, &mut sword_tries) {
                Err(Fail::Died) => {
                    self.recover()?;
                    continue;
                }
                Err(Fail::Soft(_)) => {}
                other => other?,
            }
            let (w, have) = self.plan_input(wanted);
            let (_, left) = self.without_hunts(w, &have);
            if !left.is_empty() && left != last_left {
                let place = self.body.dimension().map_or("?", |d| d.name());
                self.say(format!("no hunts in the {place}: left out {}, carrying on with what is held", left.join(", ")));
                last_left = left;
            }
            let todo = self.current_plan(wanted);
            let monsters = self.hunt_hostile && self.body.is_night();
            let Some(task) = next_task_with(&todo, monsters) else {
                // only monsters are left and it is day: wait for dusk (bounded) rather than stop
                if self.hunt_hostile && !monsters && day_waits < MAX_DAY_WAITS && next_task_with(&todo, true).is_some() {
                    day_waits += 1;
                    self.body.rest(2000)?;
                    continue;
                }
                return Ok(leftover(&todo));
            };
            self.keep_stations = stations_wanted(&todo);
            let (item, count) = task.action.output();
            let key = format!("{}:{item}", kind(&task.action));
            let label = format!("{} {count} x {item}", kind(&task.action));
            self.task_label.clone_from(&label);
            if label != last {
                self.say(format!("[{} tasks left] {label}", todo.tasks.len()));
                last = label;
            }
            let done = self.upkeep().and_then(|_| self.food_chores()).and_then(|_| self.execute(task, &mut explorer));
            let why = match done {
                Ok(()) => {
                    failures.remove(&key);
                    continue;
                }
                Err(Fail::Died) => {
                    self.recover()?;
                    continue;
                }
                Err(Fail::Soft(why)) => why,
                Err(lost) => return Err(lost),
            };
            self.say(format!("{key}: {why}"));
            // the early food step's hunt with no game in sight ends the run at once (no walk)
            if why.starts_with("no animal in sight for the food step") {
                return Ok(Outcome::Stuck(why));
            }
            if why == "inventory full" {
                match self.make_room(&needed(&todo)) {
                    Ok(()) => continue,
                    Err(Fail::Soft(w)) => self.say(w),
                    Err(Fail::Died) => self.recover()?,
                    Err(e) => return Err(e),
                }
            }
            if why == "the tool is gone" {
                continue;
            }
            if !counts_toward_give_up(&why) {
                // bounded: after PREY_TRIES searches the food is left out of the goal, and the run
                // goes on with the rest (the upkeep above still runs each round)
                let food = key.strip_prefix("hunt:").unwrap_or(&key).to_string();
                let tries = prey_misses.entry(food.clone()).or_default();
                *tries += 1;
                if *tries >= PREY_TRIES {
                    self.say(format!("no {food} animal found in {PREY_TRIES} searches: left out, carrying on with the rest"));
                    self.no_prey.insert(food);
                    continue;
                }
                match self.explore_surface(&mut explorer) {
                    Ok(()) | Err(Fail::Soft(_)) => {}
                    Err(Fail::Died) => self.recover()?,
                    Err(e) => return Err(e),
                }
                continue;
            }
            let n = failures.entry(key.clone()).or_default();
            *n += 1;
            if *n >= GIVE_UP {
                return Ok(Outcome::Stuck(format!("{key}: {why}")));
            }
            if *n >= MOVE_ON {
                match self.explore_surface(&mut explorer) {
                    Ok(()) | Err(Fail::Soft(_)) => {}
                    Err(Fail::Died) => self.recover()?,
                    Err(e) => return Err(e),
                }
            } else {
                self.body.rest(1000)?;
            }
        }
        Ok(Outcome::Stuck("too many rounds".into()))
    }
}

#[cfg(test)]
mod reconnect_tests {
    use super::{should_reconnect, MAX_RECONNECTS};

    /// Live R14: a bad compressed frame ended the 45-minute run at 43 minutes; a lost connection
    /// is resumed from the state file, a bounded number of times, and nothing else is.
    #[test]
    fn a_lost_connection_is_resumed_a_bounded_number_of_times() {
        for why in ["corrupt deflate stream (frame of 5 bytes)", "connection closed", "disconnected: Disconnected", "os error 10054: reset"] {
            assert!(should_reconnect(why, 0), "{why}");
            assert!(should_reconnect(why, MAX_RECONNECTS - 1), "{why}");
            assert!(!should_reconnect(why, MAX_RECONNECTS), "{why}: bounded");
        }
    }

    #[test]
    fn a_time_limit_a_death_or_a_stop_ends_the_run() {
        for why in ["time limit reached", "disconnected: died", "disconnected: 사망", "stopped: another bot of this build failed", "no path to the stone"] {
            assert!(!should_reconnect(why, 0), "{why}");
        }
    }
}
