//! `Goal::Speedrun` (`--goal speedrun`): the Ender Dragon by the shortest legal route. It reuses
//! the stage hooks of `survival::dragon` and changes what is carried (`kit`), how many rods and
//! pearls are fetched (`route::fetch`), and the decisions between routes (`route`, `bed`).
//! Time estimates: `time`. **Not live-tested.**

pub mod bed;
pub mod kit;
pub mod route;
pub mod time;

#[cfg(test)]
mod tests;

use crate::survival::dragon;
use crate::survival::plan::Inventory;
use crate::survival::run::{Body, Outcome, Run};

/// One stage of the run after the kit, with its count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Portal,
    Rods(u32),
    Pearls(u32),
    Eyes(u32),
    Stronghold,
    Dragon,
}

/// The stages in order for what is carried. A stage whose goal is already met is left out, and
/// the pearls and rods are one trip, so a person never walks back to the Nether for the rest.
pub fn steps(have: &Inventory, seed_known: bool) -> Vec<Step> {
    let n = |k: &str| have.items.get(k).copied().unwrap_or(0);
    let eyes = route::eyes_needed(seed_known);
    let powder_eyes = n("ender_eye");
    let want = eyes.saturating_sub(powder_eyes);
    let (rods, pearls) = route::fetch(want, n("ender_pearl"), n("blaze_rod"), n("blaze_powder"));
    let mut out = vec![Step::Portal];
    if rods > 0 {
        out.push(Step::Rods(want.div_ceil(2)));
    }
    if pearls > 0 {
        out.push(Step::Pearls(want));
    }
    out.extend([Step::Eyes(eyes), Step::Stronghold, Step::Dragon]);
    out
}

pub fn run<B: Body>(run: &mut Run<B>) -> Outcome {
    chain(run, true)
}

/// The stages from the portal to the dragon, one after the other, wherever the bot stands now
/// (the hooks walk through the portals). `speedrun` picks the bed strike; any other run first
/// fetches what the portal needs that the diamond kit does not hold.
pub fn chain<B: Body>(run: &mut Run<B>, speedrun: bool) -> Outcome {
    use crate::survival::nether::dimension::Dim;
    if !speedrun && run.body.dimension() == Some(Dim::Overworld) {
        // the cast-frame portal (lava and water, no diamond pick) needs the cobblestone of its platform
        let portal_kit = [("bucket", 2), ("flint_and_steel", 1), ("cobblestone", kit::CAST_BLOCKS)].iter().map(|(k, n)| (k.to_string(), *n)).collect();
        match run.run(&portal_kit) {
            Outcome::Done => {}
            other => return other,
        }
    }
    let have = run.body.carried();
    for step in steps(&have, !run.strongholds.is_empty()) {
        let out = match step {
            Step::Portal => dragon::nether_ready(run),
            Step::Rods(n) => dragon::blaze_rods(run, n),
            Step::Pearls(n) => dragon::ender_pearls(run, n),
            Step::Eyes(n) => dragon::eyes_of_ender(run, n),
            Step::Stronghold => dragon::stronghold_portal(run),
            Step::Dragon => dragon::kill_dragon_as(run, speedrun),
        };
        if out != Outcome::Done {
            return out;
        }
    }
    Outcome::Done
}
