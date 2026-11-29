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
        Goal::Speedrun => crate::survival::speedrun::run(run),
        _ => Outcome::Done,
    }
}

/// Stage 2: obsidian portal built and lit; `Done` when the bot stands ready to step through.
/// Owner: `nether/obsidian.rs`.
pub fn nether_ready<B: Body>(run: &mut Run<B>) -> Outcome {
    crate::survival::nether::obsidian_run::stage(run)
}

/// Stage 3: `n` blaze rods in the inventory. Owner: `nether/fortress.rs` and `nether/blaze.rs`.
pub fn blaze_rods<B: Body>(run: &mut Run<B>, n: u32) -> Outcome {
    let f = run.body.feet();
    let mut targets: Vec<_> = run.fortresses.iter().map(|&(x, z)| crate::survival::nether::fortress::Target { x, z, distance: (x - f.0).abs() + (z - f.2).abs() }).collect();
    targets.sort_by_key(|t| t.distance);
    crate::survival::nether::blaze_run::blaze_rods(run, n, &targets)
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
pub fn kill_dragon<B: Body>(run: &mut Run<B>) -> Outcome {
    kill_dragon_as(run, false)
}

/// [`kill_dragon`]; `speedrun` makes the bed strike the default when 5 beds are carried (the
/// `--bed-strike` / `--no-bed-strike` flags decide otherwise).
pub fn kill_dragon_as<B: Body>(run: &mut Run<B>, speedrun: bool) -> Outcome {
    use crate::survival::end::{driver, fight::Exit};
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
}
