//! The early-game order, before the goal's own stages: wool from sheep for a bed, the bed, then
//! a stack of cooked meat. The goal's stages (iron set and shield, then diamonds) follow, so the
//! bed is carried and used by `night_bed` on every night after. Each step is bounded in time; a
//! step that cannot be done is logged and the order falls through to the old behaviour.
//!
//! It runs only for the goals that start from nothing (iron, diamond, dragon), only outside the
//! Nether and the End, and not at all once the iron set is on (or carried). The meat stack is
//! reached once and then remembered in the state file, so eating does not start it again.
//! The speedrun and the blueprint builds keep their own order. **Not live-tested.**

use super::body::Body;
use super::{Outcome, Run};
use crate::survival::goal::Goal;
use crate::survival::nether::dimension::Dim;
use crate::survival::plan::Inventory;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Wool of one colour for a bed (a bed is 3 wool and 3 planks). The planner hunts white sheep
/// for `white_wool`, so the wool is white; other colours are not asked for.
pub const WOOL_FOR_BED: u32 = 3;
/// Cooked meat carried before the iron set: one stack of any kind (mutton, beef, porkchop,
/// chicken); a reading of the owner's "one set", to be confirmed.
pub const COOKED_MEAT_STACK: u32 = 64;
/// Time one step may take before the order falls through (sheep may be far off).
pub const STEP_LIMIT: Duration = Duration::from_secs(900);
/// Armor points of a full iron set (helmet, chestplate, leggings: 13 and more is the kit).
pub const IRON_SET_ARMOR: u32 = 13;

/// The cooked meats that count toward the stack (rabbit counts, but is not hunted for).
const COOKED: [&str; 5] = ["cooked_mutton", "cooked_beef", "cooked_porkchop", "cooked_chicken", "cooked_rabbit"];
/// The kinds hunted for the stack, sheep first.
const MEATS: [&str; 4] = ["cooked_mutton", "cooked_beef", "cooked_porkchop", "cooked_chicken"];

/// Whether the goal gets the early order (the speedrun, the blueprint builds and the dragon
/// hooks that start from a portal do not).
pub fn applies(goal: &Goal) -> bool {
    matches!(goal, Goal::IronGear | Goal::DiamondGear | Goal::KillDragon)
}

/// Whether the order may run in `dim`: never in the Nether, the End or another dimension.
pub fn allowed_in(dim: Option<Dim>) -> bool {
    !matches!(dim, Some(Dim::Nether | Dim::End | Dim::Other))
}

/// The iron set is on or carried: the bot is past the early game.
pub fn geared(have: &Inventory, armor: u32) -> bool {
    armor >= IRON_SET_ARMOR || ["iron_helmet", "iron_chestplate", "iron_leggings"].iter().all(|i| held(have, i) > 0)
}

fn held(have: &Inventory, item: &str) -> u32 {
    have.items.get(item).copied().unwrap_or(0) + have.tools.iter().filter(|t| t.0 == item).count() as u32
}

/// The cooked meat of every kind carried.
fn cooked_total(have: &Inventory) -> u32 {
    COOKED.iter().map(|c| held(have, c)).sum()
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
    // all four meats count toward the stack and each kind is hunted: the rest is split evenly
    // over the kinds still to come (sheep first, as the owner's flow starts with sheep)
    let total = cooked_total(have);
    if total < stack {
        let mut left = stack - total;
        for (i, kind) in MEATS.iter().enumerate() {
            let need = left.div_ceil((MEATS.len() - i) as u32);
            left -= need;
            if need > 0 {
                out.push(("cooked meat", BTreeMap::from([(kind.to_string(), held(have, kind) + need)])));
            }
        }
    }
    out
}

/// [`run_early_with`] with the owner's stack and step time.
pub fn run_early<B: Body>(run: &mut Run<B>, goal: &Goal) -> Result<(), Outcome> {
    run_early_with(run, goal, COOKED_MEAT_STACK, STEP_LIMIT)
}

/// Run the early steps. `Ok` when the goal's own stages should follow (also when a step could
/// not be done, or the order does not apply); `Err` only when the run must stop (connection
/// lost, the whole time limit).
pub fn run_early_with<B: Body>(run: &mut Run<B>, goal: &Goal, stack: u32, limit: Duration) -> Result<(), Outcome> {
    if !applies(goal) {
        return Ok(());
    }
    if !allowed_in(run.body.dimension()) {
        run.say("early order: not in the Nether or the End: skipped");
        return Ok(());
    }
    if geared(&run.body.carried(), run.body.armor_points()) {
        run.say("early order: the iron set is on or carried: skipped");
        return Ok(());
    }
    // one meat kind with no animal in reach means the others are not near either: stop there
    let mut meat_gone = false;
    for (name, wanted) in steps(&run.body.carried(), stack) {
        if name == "cooked meat" && (meat_gone || run.state.meat_done) {
            if meat_gone {
                run.say("early order: no meat left to hunt nearby: continuing with the old order");
            }
            continue;
        }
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
                meat_gone |= name == "cooked meat";
                run.say(format!("early order: {name} took too long ({why}): continuing with the old order"));
            }
            Outcome::Interrupted(why) => return Err(Outcome::Interrupted(why)),
            other => {
                meat_gone |= name == "cooked meat";
                run.say(format!("early order: {name} not reachable ({other:?}): continuing with the old order"));
            }
        }
    }
    // the stack is reached once: remembered, so eating later does not start it again
    if cooked_total(&run.body.carried()) >= stack {
        run.state.meat_done = true;
    }
    Ok(())
}
