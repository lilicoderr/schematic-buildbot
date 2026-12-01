//! The Ender Dragon run's stage hooks (see docs/DRAGON_PLAN.md). Each function is the single
//! entry point of one stage; until its module lands it says `Outcome::NotImplemented`. The
//! module owner replaces the body of exactly one function with a call into their own file and
//! leaves the signature alone, so these edits never conflict.

use crate::survival::goal::Goal;
use crate::survival::nether::dimension::Dim;
use crate::survival::plan::hunt::{MEAT, MEATS, RAW_MEATS};
use crate::survival::run::foodplan::{self, points, Stage};
use crate::survival::run::{Body, Outcome, Run};
use std::collections::BTreeMap;

fn pending(stage: &str, module: &str) -> Outcome {
    Outcome::NotImplemented(format!("{stage} (module {module} has not landed)"))
}

/// Run the hook of a dragon-run goal, after its gear stages are done. Goals without a hook
/// are `Done`.
pub fn run_stage<B: Body>(run: &mut Run<B>, goal: &Goal) -> Outcome {
    match goal {
        Goal::NetherReady => nether_ready(run),
        Goal::BlazeRods(n) => blaze_rods(run, *n),
        Goal::EnderPearls(n) => ender_pearls(run, *n),
        Goal::EyesOfEnder(n) => eyes_of_ender(run, *n),
        Goal::StrongholdPortal => stronghold_portal(run),
        Goal::KillDragon => kill_dragon(run),
        Goal::Speedrun => crate::survival::speedrun::run(run),
        _ => Outcome::Done,
    }
}

/// How far from the bot a portal is looked for.
const PORTAL_SCAN: i32 = 24;

/// Stand in the `want` dimension: nothing for bodies that do not know theirs, otherwise walk to
/// the nearest lit portal and step through (Overworld <-> Nether, Overworld -> End).
pub fn ensure_dimension<B: Body>(run: &mut Run<B>, want: Dim) -> Result<(), Outcome> {
    let Some(now) = run.body.dimension() else { return Ok(()) };
    if now == want {
        return Ok(());
    }
    let block = match (now, want) {
        (Dim::Overworld, Dim::Nether) | (Dim::Nether, Dim::Overworld) => "nether_portal",
        (Dim::Overworld, Dim::End) => "end_portal",
        _ => return Err(Outcome::Stuck(format!("no way from the {} to the {}", now.name(), want.name()))),
    };
    let found = match nearest_portal(run, block) {
        Some(at) => Some(at),
        // far from it (the fortress, the warped forest): walk back to where the portal was
        None => match run.portal_in.get(&now).copied() {
            Some(c) => {
                if let Err(e) = run.travel_to(c.0, c.2, 3) {
                    let f = run.body.feet();
                    run.say(format!("walking back to the {} portal stopped at {f:?}: {e}", now.name()));
                }
                nearest_portal(run, block)
            }
            None => None,
        },
    };
    let Some(at) = found else {
        let remembered = run.portal_in.get(&now).map_or(String::new(), |c| format!(" (remembered at {c:?})"));
        return Err(Outcome::Stuck(format!("no {block} within {PORTAL_SCAN} blocks to go to the {}{remembered}", want.name())));
    };
    // the first step into the Nether is taken with the food stocked (see `nether_food_gate`)
    if (now, want) == (Dim::Overworld, Dim::Nether) {
        nether_food_gate(run)?;
    }
    run.note_portal(now, at);
    if want == Dim::End {
        run.note_end_portal(at);
    }
    let _ = run.travel_to(at.0, at.2, 1);
    if let Err(e) = run.body.use_portal() {
        return Err(Outcome::Stuck(format!("portal to the {}: {e}", want.name())));
    }
    run.dimension_changed();
    match run.body.dimension() {
        Some(d) if d == want => {
            run.note_portal(want, run.body.feet());
            Ok(())
        }
        other => Err(Outcome::Stuck(format!("stepped through the portal but stand in {other:?}, not the {}", want.name()))),
    }
}

/// Cooked beef (8 hunger points each) carried before the first step into the Nether: the
/// foodplan want for that stage is the floor, and this is the owner's "plenty of food".
pub const NETHER_COOKED_MEAT: u32 = 32;
/// All meat carried, raw or cooked, of any kind: what a pooled meat want counts.
fn meat_pool(carried: &crate::survival::plan::Inventory) -> u32 {
    MEATS.iter().chain(RAW_MEATS.iter()).map(|k| carried.items.get(*k).copied().unwrap_or(0)).sum()
}

/// Hunger points of the raw meat carried, each kind counted as the cooked item it becomes.
fn raw_meat_points(carried: &crate::survival::plan::Inventory) -> u32 {
    MEATS.iter().zip(RAW_MEATS).map(|(cooked, raw)| carried.items.get(raw).copied().unwrap_or(0) * points(cooked)).sum()
}

/// Rounds of cooking and hunting for that food before the bot stays in the Overworld.
const NETHER_FOOD_ROUNDS: u32 = 2;

/// Before the bot steps from the Overworld into the Nether it carries the foodplan want for that
/// stage and [`NETHER_COOKED_MEAT`] cooked meat. Short of it, the food is gathered with the normal
/// planner for a bounded number of rounds; if it is still short the bot does not go in.
fn nether_food_gate<B: Body>(run: &mut Run<B>) -> Result<(), Outcome> {
    let beef = points("cooked_beef");
    let target = foodplan::need(Stage::Nether).1.max(NETHER_COOKED_MEAT * beef);
    // the pooled meat want counts items, whatever kind: the smallest meal (rabbit) sets their number
    let smallest = points("cooked_rabbit");
    // only cooked food counts here: raw meat is cooked first (below), then counted again
    let mut have = foodplan::cooked_units(&run.body.carried());
    for round in 1..=NETHER_FOOD_ROUNDS {
        if have >= target {
            break;
        }
        // the raw meat held is cooked first and counts for its own hunger points: only the rest needs meals
        let raw_points = raw_meat_points(&run.body.carried());
        let meals = (target - have).saturating_sub(raw_points).div_ceil(smallest);
        run.say(format!("food for the Nether short: {have} of {target} hunger points; cooking {meals} more meals (round {round}/{NETHER_FOOD_ROUNDS})"));
        // a pooled meat want: all meat carried, raw or cooked, counts toward it; the meals come on top
        let mut wanted: BTreeMap<String, u32> = BTreeMap::new();
        wanted.insert(MEAT.to_string(), meat_pool(&run.body.carried()) + meals);
        let out = run.run(&wanted);
        // the stock is read again before deciding, whatever the round ended with
        have = foodplan::cooked_units(&run.body.carried());
        if out != Outcome::Done {
            run.say(format!("food for the Nether: the gathering stopped with {out:?}"));
            break;
        }
    }
    if have >= target {
        run.say(format!("food for the Nether: {have} of {target} hunger points carried, going in"));
        return Ok(());
    }
    run.say(format!("not going into the Nether: {have} of {target} hunger points of food after {NETHER_FOOD_ROUNDS} rounds"));
    Err(Outcome::Stuck(format!("food for the Nether: {have} of {target} hunger points carried")))
}

/// The nearest lit portal block of this kind within [`PORTAL_SCAN`] blocks.
fn nearest_portal<B: Body>(run: &Run<B>, block: &str) -> Option<(i32, i32, i32)> {
    let f = run.body.feet();
    let mut best: Option<(i32, (i32, i32, i32))> = None;
    for dx in -PORTAL_SCAN..=PORTAL_SCAN {
        for dz in -PORTAL_SCAN..=PORTAL_SCAN {
            for dy in -8..=8 {
                let p = crate::world::BlockPos::new(f.0 + dx, f.1 + dy, f.2 + dz);
                let d = dx.abs() + dz.abs() + dy.abs();
                if run.body.block(p) == Some(block) && best.is_none_or(|b| d < b.0) {
                    best = Some((d, (p.x, p.y, p.z)));
                }
            }
        }
    }
    best.map(|b| b.1)
}

macro_rules! ensure {
    ($run:expr, $dim:expr) => {
        if let Err(out) = ensure_dimension($run, $dim) {
            return out;
        }
    };
}

/// Stage 2: obsidian portal built and lit; `Done` when the bot stands ready to step through.
/// Owner: `nether/obsidian.rs`.
pub fn nether_ready<B: Body>(run: &mut Run<B>) -> Outcome {
    ensure!(run, Dim::Overworld);
    crate::survival::nether::obsidian_run::stage(run)
}

/// Stage 3: `n` blaze rods in the inventory. Owner: `nether/fortress.rs` and `nether/blaze.rs`.
pub fn blaze_rods<B: Body>(run: &mut Run<B>, n: u32) -> Outcome {
    ensure!(run, Dim::Nether);
    let f = run.body.feet();
    let mut targets: Vec<_> = run.fortresses.iter().map(|&(x, z)| crate::survival::nether::fortress::Target { x, z, distance: (x - f.0).abs() + (z - f.2).abs() }).collect();
    targets.sort_by_key(|t| t.distance);
    crate::survival::nether::blaze_run::blaze_rods(run, n, &targets)
}

/// Stage 3: `n` ender pearls (piglin bartering first, endermen as backup).
/// Owner: `nether/barter.rs`.
pub fn ender_pearls<B: Body>(run: &mut Run<B>, n: u32) -> Outcome {
    ensure!(run, Dim::Nether);
    crate::survival::run::endermen_live::get_pearls(run, n)
}

/// Stage 4: craft `n` eyes of ender from rods and pearls. Owner: `survival/stronghold/*`.
pub fn eyes_of_ender<B: Body>(run: &mut Run<B>, n: u32) -> Outcome {
    match run.body.strong() {
        Some(body) => crate::survival::stronghold::run::eyes_outcome(body, n),
        None => Outcome::NotImplemented("EyesOfEnder (this body has no stronghold actions)".into()),
    }
}

/// Stage 4: triangulate, travel, dig down and stand in the portal room.
/// Owner: `survival/stronghold/*`.
pub fn stronghold_portal<B: Body>(run: &mut Run<B>) -> Outcome {
    ensure!(run, Dim::Overworld);
    let strongholds = run.strongholds.clone();
    let found = run.body.strong().map(|body| crate::survival::stronghold::run::portal_outcome_at(body, &crate::survival::stronghold::run::Config { seed_strongholds: strongholds }));
    if let Some((_, Some(dive))) = &found {
        run.stronghold_dive = Some(*dive);
    }
    match found.map(|f| f.0) {
        Some(out) => out,
        None => Outcome::NotImplemented("StrongholdPortal (this body has no stronghold actions)".into()),
    }
}

/// Stages 5-6: fill the frame, enter the End, kill the dragon. Owner: `survival/end/*`.
pub fn kill_dragon<B: Body>(run: &mut Run<B>) -> Outcome {
    // a body that knows its dimension and is not in the End yet has stages 2-4 still to do
    // (`ender-dragon`); the per-stage test starts in the End and goes straight to the fight
    match run.body.dimension() {
        Some(d) if d != Dim::End => crate::survival::speedrun::chain(run, false),
        _ => kill_dragon_as(run, false),
    }
}

/// [`kill_dragon`]; `speedrun` makes the bed strike the default when 5 beds are carried (the
/// `--bed-strike` / `--no-bed-strike` flags decide otherwise).
pub fn kill_dragon_as<B: Body>(run: &mut Run<B>, speedrun: bool) -> Outcome {
    use crate::survival::end::driver;
    let mut deaths = 0;
    let had_bow = run.body.count("bow") > 0;
    loop {
        let out = fight_in_end(run, speedrun);
        match out {
            Outcome::Stuck(ref m) if m == driver::DIED_IN_END => {
                if deaths >= MAX_REENTRIES {
                    return Outcome::Stuck(format!("{} - gave up after {deaths} re-entries", driver::DIED_IN_END));
                }
                deaths += 1;
                run.say(format!("died in the End; re-entering ({deaths}/{MAX_REENTRIES})"));
                if let Err(o) = reenter(run, had_bow) {
                    return o;
                }
            }
            other => return other,
        }
    }
}

/// How often a death in the End is answered with another walk to the stronghold portal.
pub const MAX_REENTRIES: u32 = 2;

/// After a death in the End: respawn in the overworld, regear what was lost (bow, arrows,
/// blocks, food) and stand in the End again through the remembered portal.
fn reenter<B: Body>(run: &mut Run<B>, had_bow: bool) -> Result<(), Outcome> {
    if let Err(e) = run.body.respawn() {
        return Err(Outcome::Stuck(format!("respawn after dying in the End: {e}")));
    }
    run.dimension_changed();
    if let Some(c) = run.end_portal {
        run.note_portal(Dim::Overworld, c);
    }
    let mut need = std::collections::BTreeMap::new();
    if had_bow && run.body.count("bow") == 0 {
        need.insert("bow".to_string(), 1);
    }
    for (item, n) in [("arrow", if had_bow { 16 } else { 0 }), ("cobblestone", 64), (MEAT, 8)] {
        let have = if item == MEAT { meat_pool(&run.body.carried()) } else { run.body.count(item) };
        if n > 0 && have < n / 2 {
            need.insert(item.to_string(), n);
        }
    }
    if !need.is_empty() {
        match run.run(&need) {
            Outcome::Done => {}
            other => return Err(other),
        }
    }
    // the portal room lies underground: walk above it, dig down to the masonry and find the room
    if let Some(c) = run.stronghold_dive.or(run.end_portal) {
        if let Err(e) = run.travel_to(c.0, c.2, 3) {
            run.say(format!("walking back to the stronghold stopped: {e}"));
        }
        if nearest_portal(run, "end_portal").is_none() {
            if let Some(strong) = run.body.strong() {
                let down = crate::survival::stronghold::run::dig_in(strong).and_then(|()| crate::survival::stronghold::portal_room::find_room(strong).map(drop));
                if let Err(e) = down {
                    return Err(Outcome::Stuck(format!("the way back into the stronghold: {e}")));
                }
            }
        }
    }
    ensure_dimension(run, Dim::End)
}

fn fight_in_end<B: Body>(run: &mut Run<B>, speedrun: bool) -> Outcome {
    use crate::survival::end::{driver, fight::Exit};
    ensure!(run, Dim::End);
    let beds: u32 = crate::survival::combat::bed_live::COLOURS.iter().map(|c| run.body.count(&format!("{c}_bed"))).sum();
    let bed_strike = run.bed_strike.unwrap_or(speedrun && beds >= crate::survival::speedrun::bed::BEDS);
    match run.body.end_body() {
        Some(end) => driver::drive_with(end, Exit::Stay, driver::MAX_TICKS, bed_strike),
        None => pending("KillDragon", "survival/end (this body has no tick-level End control)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::run::mock::Mock;
    use crate::survival::run::state::State;

    #[test]
    fn the_blaze_stage_walks_to_the_seed_fortress_first() {
        fn nether(p: crate::world::BlockPos) -> &'static str {
            if p.y <= 63 { "netherrack" } else { "air" }
        }
        let mut run = Run::new(Mock::new(nether), State::default());
        run.fortresses = vec![(300, 0), (20, 0)];
        // no spawner anywhere: it stops Stuck, having walked to the nearest point
        assert!(matches!(blaze_rods(&mut run, 3), Outcome::Stuck(_)));
        assert!(run.body.feet.0 >= 10, "it went toward the fortress: {:?}", run.body.feet);
    }

    fn flat(p: crate::world::BlockPos) -> &'static str {
        if p.y >= 64 { "air" } else { "stone" }
    }

    #[test]
    fn the_first_step_into_the_nether_waits_for_the_food() {
        let mut mock = Mock::new(flat);
        mock.dim = Some(Dim::Overworld);
        mock.changed.insert(crate::world::BlockPos::new(3, 64, 0), "nether_portal");
        let mut run = Run::new(mock, State::default());
        let out = ensure_dimension(&mut run, Dim::Nether);
        let Err(Outcome::Stuck(why)) = out else { panic!("expected a stop before the portal, got {out:?}") };
        assert!(why.starts_with("food for the Nether"), "{why}");
        assert_eq!(run.body.dimension(), Some(Dim::Overworld), "it did not step through");
    }

    #[test]
    fn with_plenty_of_food_the_bot_goes_on_to_the_portal_and_remembers_it() {
        let mut mock = Mock::new(flat);
        mock.dim = Some(Dim::Overworld);
        mock.changed.insert(crate::world::BlockPos::new(3, 64, 0), "nether_portal");
        // 32 cooked beef: 256 hunger points, above the foodplan want for the Nether
        mock.inv.add("cooked_beef", NETHER_COOKED_MEAT, None);
        let mut run = Run::new(mock, State::default());
        let out = ensure_dimension(&mut run, Dim::Nether);
        let Err(Outcome::Stuck(why)) = out else { panic!("the mock has no way through a portal: {out:?}") };
        assert!(why.starts_with("portal to the nether"), "the gate let it through: {why}");
        assert_eq!(run.state.portal_in.get("overworld"), Some(&(3, 64, 0)), "the portal is in the state file");
    }

    #[test]
    fn after_a_restart_the_remembered_portal_is_walked_back_to() {
        // a state file from the earlier session: the Overworld portal stands at (40, 64, 0)
        let state = State::parse("survival-state 1\nportal overworld 40 64 0\n").expect("a state file");
        let mut mock = Mock::new(flat);
        mock.dim = Some(Dim::Overworld);
        mock.changed.insert(crate::world::BlockPos::new(40, 64, 0), "nether_portal");
        mock.inv.add("cooked_beef", NETHER_COOKED_MEAT, None);
        let mut run = Run::new(mock, state);
        let out = ensure_dimension(&mut run, Dim::Nether);
        let Err(Outcome::Stuck(why)) = out else { panic!("the mock has no way through a portal: {out:?}") };
        assert!(why.starts_with("portal to the nether"), "found the remembered portal: {why}");
        assert!(run.body.feet.0 >= 37, "it walked back to the remembered portal: {:?}", run.body.feet);
    }

    #[test]
    fn raw_meat_is_not_food_for_the_nether_gate_until_cooked() {
        let mut mock = Mock::new(flat);
        mock.dim = Some(Dim::Overworld);
        mock.changed.insert(crate::world::BlockPos::new(3, 64, 0), "nether_portal");
        // 32 raw beef is 256 hunger points by the foodplan table, but none of it is cooked
        mock.inv.add("beef", NETHER_COOKED_MEAT, None);
        let mut run = Run::new(mock, State::default());
        let out = ensure_dimension(&mut run, Dim::Nether);
        let Err(Outcome::Stuck(why)) = out else { panic!("expected a stop before the portal, got {out:?}") };
        assert!(why.starts_with("food for the Nether") && why.contains(": 0 of"), "{why}");
        assert_eq!(run.body.dimension(), Some(Dim::Overworld), "it did not step through");
    }
}
