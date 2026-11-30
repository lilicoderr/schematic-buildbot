//! The Ender Dragon run's stage hooks (see docs/DRAGON_PLAN.md). Each function is the single
//! entry point of one stage; until its module lands it says `Outcome::NotImplemented`. The
//! module owner replaces the body of exactly one function with a call into their own file and
//! leaves the signature alone, so these edits never conflict.

use crate::survival::goal::Goal;
use crate::survival::nether::dimension::Dim;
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
                let _ = run.travel_to(c.0, c.2, 3);
                nearest_portal(run, block)
            }
            None => None,
        },
    };
    let Some(at) = found else { return Err(Outcome::Stuck(format!("no {block} within {PORTAL_SCAN} blocks to go to the {}", want.name()))) };
    run.portal_in.insert(now, at);
    let _ = run.travel_to(at.0, at.2, 1);
    if let Err(e) = run.body.use_portal() {
        return Err(Outcome::Stuck(format!("portal to the {}: {e}", want.name())));
    }
    run.dimension_changed();
    match run.body.dimension() {
        Some(d) if d == want => {
            run.portal_in.insert(want, run.body.feet());
            Ok(())
        }
        other => Err(Outcome::Stuck(format!("stepped through the portal but stand in {other:?}, not the {}", want.name()))),
    }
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
    match run.body.strong() {
        Some(body) => crate::survival::stronghold::run::portal_outcome(body, &crate::survival::stronghold::run::Config { seed_strongholds: strongholds }),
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
}
