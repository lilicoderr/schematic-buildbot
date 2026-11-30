//! The early-game order, before the goal's own stages: wool from sheep for a bed, the bed, then
//! a stack of cooked meat. The goal's stages (iron set and shield, then diamonds) follow, so the
//! bed is carried and used by `night_bed` on every night after. Each step is bounded in time; a
//! step that cannot be done is logged and the order falls through to the old behaviour. The
//! speedrun and the blueprint builds keep their own order. **Not live-tested.**

use super::body::Body;
use super::{Outcome, Run};
use crate::survival::goal::Goal;
use crate::survival::plan::Inventory;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Wool of one colour for a bed (a bed is 3 wool and 3 planks).
pub const WOOL_FOR_BED: u32 = 3;
/// Cooked meat carried before the iron set: one stack. Read as cooked beef (cows) plus whatever
/// other cooked meat is already carried; a reading of the owner's "one set", to be confirmed.
pub const COOKED_MEAT_STACK: u32 = 64;
/// Time one step may take before the order falls through (sheep may be far off).
pub const STEP_LIMIT: Duration = Duration::from_secs(900);

const COOKED: [&str; 5] = ["cooked_beef", "cooked_porkchop", "cooked_mutton", "cooked_chicken", "cooked_rabbit"];

/// Whether the goal gets the early order (the speedrun and blueprint builds do not).
pub fn applies(goal: &Goal) -> bool {
    matches!(
        goal,
        Goal::IronGear | Goal::DiamondGear | Goal::KillDragon | Goal::NetherReady | Goal::BlazeRods(_) | Goal::EnderPearls(_) | Goal::EyesOfEnder(_) | Goal::StrongholdPortal
    )
}

fn held(have: &Inventory, item: &str) -> u32 {
    have.items.get(item).copied().unwrap_or(0) + have.tools.iter().filter(|t| t.0 == item).count() as u32
}

/// The steps still to do for `have`, in order: (name for the log, what to carry).
pub fn steps(have: &Inventory, stack: u32) -> Vec<(&'static str, BTreeMap<String, u32>)> {
    let mut out = Vec::new();
    let has_bed = have.items.iter().any(|(k, n)| *n > 0 && k.ends_with("_bed"));
    if !has_bed {
        if held(have, "white_wool") < WOOL_FOR_BED {
            out.push(("sheep wool", BTreeMap::from([("white_wool".to_string(), WOOL_FOR_BED)])));
        }
        out.push(("bed", BTreeMap::from([("white_bed".to_string(), 1)])));
    }
    let beef = held(have, "cooked_beef");
    let others: u32 = COOKED.iter().skip(1).map(|c| held(have, c)).sum();
    if beef + others < stack {
        out.push(("cooked meat", BTreeMap::from([("cooked_beef".to_string(), stack - others)])));
    }
    out
}

/// [`run_early_with`] with the owner's stack and step time.
pub fn run_early<B: Body>(run: &mut Run<B>, goal: &Goal) -> Result<(), Outcome> {
    run_early_with(run, goal, COOKED_MEAT_STACK, STEP_LIMIT)
}

/// Run the early steps. `Ok` when the goal's own stages should follow (also when a step could
/// not be done); `Err` only when the run must stop (connection lost, the whole time limit).
pub fn run_early_with<B: Body>(run: &mut Run<B>, goal: &Goal, stack: u32, limit: Duration) -> Result<(), Outcome> {
    if !applies(goal) {
        return Ok(());
    }
    for (name, wanted) in steps(&run.body.carried(), stack) {
        run.say(format!("early order: {name} {wanted:?}"));
        let outer = run.deadline;
        let mine = Instant::now() + limit;
        run.deadline = Some(outer.map_or(mine, |d| d.min(mine)));
        let outcome = run.run(&wanted);
        run.deadline = outer;
        let outer_passed = outer.is_some_and(|d| Instant::now() >= d);
        match outcome {
            Outcome::Done => {}
            // the step's own time bound ended it: fall through; anything else stops the run
            Outcome::Interrupted(why) if Instant::now() >= mine && !outer_passed => {
                run.say(format!("early order: {name} took too long ({why}): continuing with the old order"));
            }
            Outcome::Interrupted(why) => return Err(Outcome::Interrupted(why)),
            other => run.say(format!("early order: {name} not reachable ({other:?}): continuing with the old order")),
        }
    }
    Ok(())
}
