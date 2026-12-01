//! The early-game order, before the goal's own stages: a bed (a lone bed in sight, else wool of one
//! colour from sheep and a bed of that colour), then a stack of cooked meat. The goal's stages
//! (stone tools, iron set and shield, then diamonds) follow, so the bed is carried and used by
//! `night_bed` on every night after. Each step is bounded in time; a step that cannot be done is
//! logged and the order falls through to the old behaviour.
//!
//! It runs only for the goals that start from nothing (iron, diamond, dragon), only outside the
//! Nether and the End, and not at all once the iron set is on (or carried). The meat stack is
//! reached once and then remembered in the state file, so eating does not start it again.
//! The speedrun and the blueprint builds keep their own order. **Not live-tested.**

use super::body::{soft, Body, Fail, Res};
use super::explore::Explorer;
use super::gather::Quarry;
use super::{Outcome, Run};
use crate::survival::goal::Goal;
use crate::survival::nether::dimension::Dim;
use crate::survival::plan::reserve::Reserve;
use crate::survival::plan::Inventory;
use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

/// Wool of one colour for a bed (a bed is 3 wool and 3 planks), any colour, the same three.
pub const WOOL_FOR_BED: u32 = 3;
/// Cooked meat carried before the iron set: 12, the goal's food reserve (of any kind: mutton,
/// beef, porkchop, chicken). A 64 stack took the whole meat phase in the live runs (R7), and the
/// iron stage had no time left in the 25 minutes.
pub const COOKED_MEAT_STACK: u32 = 12;
/// Logs chopped before any tool is crafted: the owner's first step (fewer when no more trees are
/// reachable in time, the order goes on with the logs there are).
pub const LOGS_FIRST: u32 = 8;
/// Time one step may take before the order falls through (sheep may be far off).
pub const STEP_LIMIT: Duration = Duration::from_secs(900);
/// The whole food step (lead's order: at most 2 minutes, animals in sight only, cook what was got).
pub const MEAT_PHASE: Duration = Duration::from_secs(120);
/// One try at the first cooked piece (per kind of meat in turn).
pub const FIRST_TRY: Duration = Duration::from_secs(120);
/// Food (of 20) at which hunger counts as safe for the iron stage without a cooked piece.
pub const SAFE_FOOD: i32 = 14;
/// Time the later food hunt may take (only when hunger is low or no cooked meat is carried).
pub const TOP_UP_LIMIT: Duration = Duration::from_secs(120);

/// The reserve the goal's stages hold once the meat phase is over (the iron gate). While a cooked
/// piece is carried, or hunger is safe, the reserve's food top-up is dropped from the stages, so
/// the meat stack cannot block the iron stage; [`top_up_after_iron`] tops it up later. Otherwise
/// the reserve is kept as it was.
pub fn iron_gate_reserve(reserve: Option<Reserve>, _have: &Inventory, _food: i32) -> Option<Reserve> {
    // the iron stages never wait for food: the later hunt (bounded) feeds the bot when it is needed
    reserve.map(|r| Reserve { food: 0, ..r })
}

/// Beds (the early bed step and sleeping through the night in one) are OFF: the bot plays on a
/// multiplayer server, so no bed and no wool hunt for one. The code stays, behind this switch.
pub const BED_SLEEP: bool = false;
/// Armor points of a full iron set (helmet, chestplate, leggings: 13 and more is the kit).
pub const IRON_SET_ARMOR: u32 = 13;

/// Wool names by the sheep's colour index (the low four bits of its wool byte).
pub const WOOL: [&str; 16] = [
    "white_wool", "orange_wool", "magenta_wool", "light_blue_wool", "yellow_wool", "lime_wool", "pink_wool",
    "gray_wool", "light_gray_wool", "cyan_wool", "purple_wool", "blue_wool", "brown_wool", "green_wool",
    "red_wool", "black_wool",
];
/// Bed names by colour, in the same order as [`WOOL`].
pub const BEDS: [&str; 16] = [
    "white_bed", "orange_bed", "magenta_bed", "light_blue_bed", "yellow_bed", "lime_bed", "pink_bed",
    "gray_bed", "light_gray_bed", "cyan_bed", "purple_bed", "blue_bed", "brown_bed", "green_bed", "red_bed",
    "black_bed",
];

/// The cooked meats that count toward the stack (rabbit counts, but is not hunted for).
const COOKED: [&str; 5] = ["cooked_mutton", "cooked_beef", "cooked_porkchop", "cooked_chicken", "cooked_rabbit"];
/// The kinds hunted for the stack, sheep first.
const MEATS: [&str; 5] = ["cooked_mutton", "cooked_beef", "cooked_porkchop", "cooked_chicken", "cooked_rabbit"];

/// Whether the goal gets the early order (the speedrun, the blueprint builds and the dragon
/// hooks that start from a portal do not).
pub fn applies(goal: &Goal) -> bool {
    // KillDragon keeps its stages as before the early order: with the early order its Nether
    // portal stage finds no flat cast site near the pit the bot is left in (dragon_e2e)
    matches!(goal, Goal::IronGear | Goal::DiamondGear)
}

/// Whether the order may run in `dim`: never in the Nether, the End or another dimension.
pub fn allowed_in(dim: Option<Dim>) -> bool {
    !matches!(dim, Some(Dim::Nether | Dim::End | Dim::Other))
}

/// The iron set is on or carried: the bot is past the early game.
pub fn geared(have: &Inventory, armor: u32) -> bool {
    armor >= IRON_SET_ARMOR || ["iron_helmet", "iron_chestplate", "iron_leggings"].iter().all(|i| held(have, i) > 0)
}

/// A sword of any material is carried (in the bag or held as a tool).
pub fn sword_held(have: &Inventory) -> bool {
    have.items.iter().any(|(k, n)| k.ends_with("_sword") && *n > 0) || have.tools.iter().any(|t| t.0.ends_with("_sword"))
}

fn held(have: &Inventory, item: &str) -> u32 {
    have.items.get(item).copied().unwrap_or(0) + have.tools.iter().filter(|t| t.0 == item).count() as u32
}

/// The colour index of the first colour with [`WOOL_FOR_BED`] wool carried (any colour, the
/// same three); `None` while the colours are mixed or short.
pub fn wool_colour(have: &Inventory) -> Option<usize> {
    (0..WOOL.len()).find(|&c| held(have, WOOL[c]) >= WOOL_FOR_BED)
}

/// The cooked meat of every kind carried.
fn cooked_total(have: &Inventory) -> u32 {
    COOKED.iter().map(|c| held(have, c)).sum()
}

/// The cooked meat steps still to do for `have`, in order: (name for the log, what to carry).
pub fn meat_steps(have: &Inventory, stack: u32) -> Vec<(&'static str, BTreeMap<String, u32>)> {
    let mut out = Vec::new();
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

/// The logs step: [`LOGS_FIRST`] logs before the wooden tools. Bounded by `limit`; a stop of the
/// run is the only thing that ends the order here.
pub fn logs_step<B: Body>(run: &mut Run<B>, limit: Duration) -> Result<(), Outcome> {
    let logs: u32 = run.body.carried().items.iter().filter(|(k, _)| k.ends_with("_log")).map(|(_, n)| *n).sum();
    if logs >= LOGS_FIRST {
        return Ok(());
    }
    let want = BTreeMap::from([("oak_log".to_string(), LOGS_FIRST)]);
    run.say(format!("early order: logs {want:?}"));
    let outer = run.deadline;
    let mine = Instant::now() + limit;
    run.deadline = Some(outer.map_or(mine, |d| d.min(mine)));
    let outcome = run.run(&want);
    run.deadline = outer;
    let outer_passed = outer.is_some_and(|d| Instant::now() >= d);
    match outcome {
        Outcome::Done => Ok(()),
        Outcome::Interrupted(why) if Instant::now() >= mine && !outer_passed => {
            run.say(format!("early order: logs took too long ({why}): continuing with the logs there are"));
            Ok(())
        }
        Outcome::Interrupted(why) => Err(Outcome::Interrupted(why)),
        other => {
            run.say(format!("early order: logs not all reachable ({other:?}): continuing with the logs there are"));
            Ok(())
        }
    }
}

/// [`run_early_with`] with the owner's stack and step time.
pub fn run_early<B: Body>(run: &mut Run<B>, goal: &Goal) -> Result<(), Outcome> {
    run_early_with(run, goal, COOKED_MEAT_STACK, STEP_LIMIT)
}

/// Turn the stop of a bounded step into the order's: a step that used its own time falls through,
/// anything else (the run's time limit, a death, a lost connection) stops the run.
fn bounded<B: Body>(run: &mut Run<B>, what: &str, limit: Duration, outer: Option<Instant>, result: Res<()>) -> Result<(), Outcome> {
    let mine = Instant::now() + limit;
    let outer_passed = outer.is_some_and(|d| Instant::now() >= d);
    match result {
        Ok(()) => Ok(()),
        Err(Fail::Soft(why)) => {
            run.say(format!("early order: {what} not reachable ({why}): continuing with the old order"));
            Ok(())
        }
        Err(Fail::Lost(why)) if Instant::now() >= mine && !outer_passed => {
            run.say(format!("early order: {what} took too long ({why}): continuing with the old order"));
            Ok(())
        }
        Err(e) => {
            run.state.save();
            Err(Outcome::Interrupted(e.to_string()))
        }
    }
}

/// The bed step: a lone bed in sight is taken (the protection rules decide what is lone); else
/// sheep are hunted for wool until one colour has three, and a bed of that colour is crafted.
/// Bounded by `limit`; every way out but a stop of the run falls through with a log line.
pub(super) fn bed_step<B: Body>(run: &mut Run<B>, limit: Duration) -> Result<(), Outcome> {
    if let Some(bed) = run.carried_bed() {
        run.say(format!("early order: bed {bed} already carried: skipped"));
        return Ok(());
    }
    let outer = run.deadline;
    let mine = Instant::now() + limit;
    run.deadline = Some(outer.map_or(mine, |d| d.min(mine)));
    let result = bed_inner(run);
    run.deadline = outer;
    bounded(run, "bed", limit, outer, result)
}

fn bed_inner<B: Body>(run: &mut Run<B>) -> Res<()> {
    // a bed in sight that the protection rules allow: broken and picked up (no hunting)
    let beds: Vec<&str> = BEDS.to_vec();
    let quarry = Quarry { items: beds.clone(), blocks: beds, total: 1, needs_tool: false };
    let mut banned = HashSet::new();
    run.dig_ok.clear();
    run.sign_ok.clear();
    if run.mine_one(&quarry, &mut banned)? && run.carried_bed().is_some() {
        run.say("early order: a bed in sight taken");
        return Ok(());
    }
    if wool_colour(&run.body.carried()).is_none() {
        run.say(format!("early order: sheep wool {:?}", WOOL_FOR_BED));
        let mut explorer = Explorer::default();
        run.hunt_wool(&mut explorer)?;
    }
    let Some(colour) = wool_colour(&run.body.carried()) else {
        return soft("no three wool of one colour");
    };
    let want = BTreeMap::from([(BEDS[colour].to_string(), 1)]);
    run.say(format!("early order: bed {want:?}"));
    match run.run(&want) {
        Outcome::Done => Ok(()),
        Outcome::Interrupted(why) => Err(Fail::Lost(why)),
        other => soft(format!("bed not made ({other:?})")),
    }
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
    if BED_SLEEP {
        bed_step(run, limit)?;
    }
    // the meat phase (any food animal) shares one bound: the steps of all kinds together
    let phase = Instant::now() + MEAT_PHASE.min(limit);
    let mut steps: Vec<(&'static str, BTreeMap<String, u32>, Option<Duration>)> =
        meat_steps(&run.body.carried(), stack).into_iter().map(|(n, w)| (n, w, None)).collect();
    // one cooked piece first, of whichever kind is in reach (each try is short): cooking is
    // proven (furnace, fuel) before the stack is hunted
    if cooked_total(&run.body.carried()) == 0 {
        let first: Vec<_> = MEATS
            .iter()
            .map(|k| ("first cooked meat", BTreeMap::from([(k.to_string(), 1)]), Some(FIRST_TRY)))
            .collect();
        steps.splice(0..0, first);
    }
    run.hunt_in_sight = true;
    for (name, wanted, own) in steps {
        if run.state.meat_done || Instant::now() >= phase {
            break;
        }
        // a first try is skipped once a piece is cooked
        if own.is_some() && cooked_total(&run.body.carried()) > 0 {
            continue;
        }
        run.say(format!("early order: {name} {wanted:?}"));
        let outer = run.deadline;
        let mine = own.map_or(phase, |t| (Instant::now() + t).min(phase));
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
            other => {
                run.say(format!("early order: {name} not reachable ({other:?}): continuing with the old order"));
            }
        }
    }
    run.hunt_in_sight = false;
    // the stack is reached once: remembered, so eating later does not start it again
    if cooked_total(&run.body.carried()) >= stack {
        run.state.meat_done = true;
    }
    Ok(())
}

/// The meat top-up after the iron stage: the stack is hunted again, bounded by [`TOP_UP_LIMIT`]. A
/// stop of the run ends it; a step that is not reachable is logged and the next kind is tried.
pub fn top_up_after_iron<B: Body>(run: &mut Run<B>, stack: u32) -> Result<(), Outcome> {
    let hungry = run.body.food() < SAFE_FOOD;
    let none_cooked = cooked_total(&run.body.carried()) == 0;
    if !(hungry || none_cooked) {
        return Ok(());
    }
    // the nearest game of any kind in sight (see `prey_meal`); with none in sight, the first kind
    let steps: Vec<(&str, BTreeMap<String, u32>)> = match run.prey_meal(4) {
        Some(one) => vec![("nearest game", one)],
        None => meat_steps(&run.body.carried(), stack).into_iter().take(1).collect(),
    };
    if steps.is_empty() {
        return Ok(());
    }
    let phase = Instant::now() + TOP_UP_LIMIT;
    for (name, wanted) in steps {
        run.say(format!("later food hunt ({name}): {wanted:?}"));
        let outer = run.deadline;
        run.deadline = Some(outer.map_or(phase, |d| d.min(phase)));
        let outcome = run.run(&wanted);
        run.deadline = outer;
        let outer_passed = outer.is_some_and(|d| Instant::now() >= d);
        match outcome {
            Outcome::Done => {}
            Outcome::Interrupted(why) if Instant::now() >= phase && !outer_passed => {
                run.say(format!("later food hunt took too long ({why}): stopped here"));
            }
            Outcome::Interrupted(why) => return Err(Outcome::Interrupted(why)),
            other => run.say(format!("later food hunt not reachable ({other:?})")),
        }
    }
    if cooked_total(&run.body.carried()) >= stack {
        run.state.meat_done = true;
    }
    Ok(())
}
