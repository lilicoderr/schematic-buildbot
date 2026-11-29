//! The Ender Dragon run's stage hooks (see docs/DRAGON_PLAN.md). Each function is the single
//! entry point of one stage; until its module lands it says `Outcome::NotImplemented`. The
//! module owner replaces the body of exactly one function with a call into their own file and
//! leaves the signature alone, so these edits never conflict.

use crate::survival::goal::Goal;
use crate::survival::run::{Body, Outcome, Run};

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
        _ => Outcome::Done,
    }
}

/// Stage 2: obsidian portal built and lit; `Done` when the bot stands ready to step through.
/// Owner: `nether/obsidian.rs`.
pub fn nether_ready<B: Body>(run: &mut Run<B>) -> Outcome {
    crate::survival::nether::obsidian_run::stage(run)
}

/// Stage 3: `n` blaze rods in the inventory. Owner: `nether/fortress.rs` and `nether/blaze.rs`.
pub fn blaze_rods<B: Body>(_run: &mut Run<B>, _n: u32) -> Outcome {
    pending("BlazeRods", "nether/fortress.rs, nether/blaze.rs")
}

/// Stage 3: `n` ender pearls (piglin bartering first, endermen as backup).
/// Owner: `nether/barter.rs`.
pub fn ender_pearls<B: Body>(run: &mut Run<B>, n: u32) -> Outcome {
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
    let strongholds = run.strongholds.clone();
    match run.body.strong() {
        Some(body) => crate::survival::stronghold::run::portal_outcome(body, &crate::survival::stronghold::run::Config { seed_strongholds: strongholds }),
        None => Outcome::NotImplemented("StrongholdPortal (this body has no stronghold actions)".into()),
    }
}

/// Stages 5-6: fill the frame, enter the End, kill the dragon. Owner: `survival/end/*`.
pub fn kill_dragon<B: Body>(_run: &mut Run<B>) -> Outcome {
    pending("KillDragon", "survival/end")
}
