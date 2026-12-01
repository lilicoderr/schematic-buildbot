//! The `NetherReady` stage: pick the cheapest obsidian route, get ten obsidian (or cast the
//! frame in place), build the portal and light it. Needs a body that can work near lava
//! (`Body::nether`); any other body leaves the stage to a person. **Not live-tested.**

use super::body::NetherBody;
use super::cast_frame::plan_frame_cast;
use super::frame::{best_frame, Frame};
use super::lava::SPREAD_OVERWORLD;
use super::obsidian::{choose_route, lit_state, mine_safe, plan_pours, Lit, ObsidianCtx, Route};
use super::portal_build::find_site;
use super::refill::{refill, Fluid, SourceBook};
use super::run;
use super::run_frame::{cast_frame, find_cast_site, light_cast_frame};
use super::travel::{no_guard, travel};
use super::world::View;
use crate::survival::act::error::{fail, Result};
use crate::survival::run::{Body, Outcome, Run};
use crate::world::BlockPos;

const TEMP: &str = "cobblestone";
const SEARCH: usize = 64;

fn dist(a: (i32, i32, i32), p: BlockPos) -> i32 {
    (a.0 - p.x).abs().max((a.2 - p.z).abs()).max((a.1 - p.y).abs())
}

/// The entry point behind `dragon::nether_ready`.
pub fn stage<B: Body>(run: &mut Run<B>) -> Outcome {
    let Some(body) = run.body.nether() else {
        return Outcome::NeedsPerson(vec!["a body that can work near lava (obsidian and the portal)".into()]);
    };
    match ready(body) {
        Ok(()) => Outcome::Done,
        Err(e) => Outcome::Stuck(format!("nether portal: {e}")),
    }
}

fn context(body: &dyn NetherBody) -> ObsidianCtx {
    let me = body.cell();
    let pool: Vec<BlockPos> = body.find(&["lava"], SEARCH).into_iter().filter(|&p| body.fluid_level(p) == Some(0)).collect();
    let loose: Vec<BlockPos> = body.find(&["obsidian"], SEARCH).into_iter().filter(|&p| mine_safe(body, p)).collect();
    let carried = body.count("obsidian");
    ObsidianCtx {
        diamond_pick: body.count("diamond_pickaxe") > 0,
        diamonds: body.count("diamond"),
        buckets: body.count("bucket") + body.count("water_bucket") + body.count("lava_bucket"),
        iron_ingots: body.count("iron_ingot"),
        pool_sources: pool.len() as i32,
        pool_dist: pool.first().map_or(0, |&p| dist(me, p)),
        loose_obsidian: if carried >= 10 { carried } else { loose.len() as i32 },
        obsidian_dist: if carried >= 10 { 0 } else { loose.first().map_or(0, |&p| dist(me, p)) },
    }
}

/// The cheapest route this body can take right now (`None`: no route is possible).
pub fn chosen_route(body: &dyn NetherBody) -> Option<Route> {
    choose_route(&context(body))
}

/// Everything from the first look around to a lit portal.
pub fn ready(body: &mut dyn NetherBody) -> Result<()> {
    let near = body.find(&["nether_portal"], 1);
    if let Some((f, _)) = near.first().and_then(|&p| best_frame(&*body, &[p], 5)) {
        if lit_state(&*body, &f) == Lit::Lit {
            return Ok(());
        }
    }
    let Some(route) = chosen_route(&*body) else { return fail("no obsidian route is possible with what is at hand") };
    match route {
        Route::Carry => {}
        Route::MineExisting => {
            let targets: Vec<BlockPos> = body.find(&["obsidian"], SEARCH).into_iter().filter(|&p| mine_safe(&*body, p)).collect();
            mine_all(body, &targets)?;
        }
        Route::PourAndMine => pour_and_mine(body)?,
        Route::CastFrame => return cast_route(body),
    }
    if body.count("obsidian") < 10 {
        return fail(format!("only {} obsidian after the {route:?} route", body.count("obsidian")));
    }
    let Some(f) = find_site(&*body, body.cell(), 16) else { return fail("no clear flat site for the portal") };
    run::build_portal(body, &f, TEMP)?;
    verify(&*body, &f)
}

fn verify(v: &dyn View, f: &Frame) -> Result<()> {
    if lit_state(v, f) == Lit::Lit { Ok(()) } else { fail("the interior did not turn into portal blocks") }
}

/// Mine `targets` until ten obsidian are carried. A block that cannot be reached for now (a
/// buried row of a ruined portal has no free face until the row above is gone) is left for a
/// second look; the stage fails only when nothing at all could be mined.
fn mine_all(body: &mut dyn NetherBody, targets: &[BlockPos]) -> Result<()> {
    // top first: a block whose floor was mined away is no longer safe to mine (its drop falls)
    let mut left: Vec<BlockPos> = targets.to_vec();
    left.sort_by_key(|p| std::cmp::Reverse(p.y));
    let mut last_err = None;
    for _ in 0..3 {
        let mut skipped = Vec::new();
        for &t in &left {
            if body.count("obsidian") >= 10 {
                return Ok(());
            }
            if !mine_safe(&*body, t) {
                continue;
            }
            match run::mine(body, t) {
                Ok(()) => run::pick_up(body, "obsidian")?,
                Err(e) => {
                    last_err = Some(e);
                    skipped.push(t);
                }
            }
        }
        if skipped.is_empty() || skipped.len() == left.len() {
            break;
        }
        left = skipped;
    }
    match last_err {
        Some(e) if body.count("obsidian") < 10 => Err(e),
        _ => Ok(()),
    }
}

fn pour_and_mine(body: &mut dyn NetherBody) -> Result<()> {
    let pool = body.find(&["lava"], SEARCH);
    let pours = plan_pours(&*body, &pool, SPREAD_OVERWORLD, 10);
    if pours.len() < 10 {
        return fail(format!("only {} safe pours at the pool", pours.len()));
    }
    let mut book = SourceBook::default();
    let mut made = Vec::new();
    for pour in &pours {
        refill(body, &mut book, Fluid::Water, &mut no_guard)?;
        // the pool can be farther than a single route searches (`route::RADIUS`): go in legs
        travel(body, pour.stand, &mut no_guard)?;
        body.use_bucket("water_bucket", pour.aim)?;
        // the water bucket is now empty and the source must be obsidian, never cobblestone
        if !body.wait_block(pour.source, &|n| n == "obsidian", 40)? {
            return fail("the pour did not make obsidian");
        }
        made.push(pour.source);
    }
    mine_all(body, &made)
}

fn cast_route(body: &mut dyn NetherBody) -> Result<()> {
    let Some(f) = find_cast_site(&*body, body.cell(), 16) else { return fail("no site for a cast frame") };
    let plan = match plan_frame_cast(&*body, &f, body.cell()) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let mut book = SourceBook::default();
    cast_frame(body, &f, &plan, TEMP, &mut book, &mut no_guard)?;
    light_cast_frame(body, &f)?;
    verify(&*body, &f)
}
