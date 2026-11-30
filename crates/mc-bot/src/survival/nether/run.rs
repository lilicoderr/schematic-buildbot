//! The runners: carry out the plans on a [`NetherBody`], re-checking safety just before each
//! step. Every loop is bounded; the first surprise stops the runner with an error.

use super::body::NetherBody;
use super::bridge::{protected, BridgeStep};
use super::frame::{best_frame, inspect, Frame};
use super::hazard::{at, safe_obsidian, safe_stand, safe_to_dig};
use super::lava::{eye, fluid_aim, lava_reach, CastPlan, Scoop};
use super::portal_build::{preflight, script, BuildStep, Supplies};
use super::route::route;
use super::world::{is, open};
use crate::nav::{cell_feet, Cell};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::safety::{gather_refusal, tree_refusal};
use crate::survival::act::terrain::visible_face;
use crate::world::{eye_to_box, BlockPos, Face, Vec3};

pub fn go(body: &mut dyn NetherBody, goal: &dyn Fn(Cell) -> bool) -> Result<Cell> {
    let path = route(&*body, body.cell(), goal);
    let Some(path) = path else { return fail("no safe route") };
    body.walk(&path)?;
    Ok(body.cell())
}

pub fn go_to(body: &mut dyn NetherBody, cell: Cell) -> Result<()> {
    go(body, &|c| c == cell).map(|_| ())
}

/// Build and light the portal on an untouched site.
pub fn build_portal(body: &mut dyn NetherBody, f: &Frame, temp: &str) -> Result<()> {
    let have = Supplies { obsidian: body.count("obsidian"), temp: body.count(temp), flint_and_steel: body.count("flint_and_steel") };
    if let Err(e) = preflight(&*body, f, have) {
        return fail(e);
    }
    for step in script(f) {
        match step {
            BuildStep::Stand(c) => go_to(body, c)?,
            BuildStep::Obsidian(at) => body.place("obsidian", at)?,
            BuildStep::Temp(at) => body.place(temp, at)?,
            BuildStep::Hang { support, face } => body.place_against("obsidian", support, face)?,
            BuildStep::Remove(at) => take_back(body, temp, at)?,
            BuildStep::Light(base) => light(body, f, base)?,
        }
    }
    Ok(())
}

/// Break a temporary block again, only if it still is the one the bot placed.
pub fn take_back(body: &mut dyn NetherBody, temp: &str, at: BlockPos) -> Result<()> {
    if !is(&*body, at, temp) || !body.placed_by_me(at) {
        return fail(format!("{at:?} is not a block this bot placed; leaving it alone"));
    }
    if !safe_to_dig(&*body, at) {
        return fail(format!("digging {at:?} would release a fluid"));
    }
    body.dig(at)
}

/// Light a complete frame by clicking the top of the frame block `base`.
pub fn light(body: &mut dyn NetherBody, f: &Frame, base: BlockPos) -> Result<()> {
    if !inspect(&*body, f).ready_to_light() {
        return fail("the frame is incomplete, blocked or already lit");
    }
    let top = Vec3::new(f64::from(base.x) + 0.5, f64::from(base.y) + 1.0, f64::from(base.z) + 0.5);
    body.use_on("flint_and_steel", base, Face::Up, top)?;
    let lit = body.wait_block(base.offset(Face::Up), &|n| n == "nether_portal", 40)?;
    if !lit || !inspect(&*body, f).lit {
        return fail("the portal did not light");
    }
    Ok(())
}

/// Fill an empty bucket at a planned source of `fluid`.
pub fn scoop(body: &mut dyn NetherBody, s: &Scoop, fluid: &str) -> Result<()> {
    go_to(body, s.stand)?;
    if !safe_stand(&*body, s.stand) || !is(&*body, s.source, fluid) || body.fluid_level(s.source) != Some(0) {
        return fail("the source changed since it was planned");
    }
    body.use_bucket("bucket", s.aim)
}

/// Cast one obsidian block. The water is taken back whether or not the cast worked.
pub fn cast(body: &mut dyn NetherBody, plan: &CastPlan, temp: &str, spread: i32) -> Result<()> {
    if body.count("lava_bucket") < 1 || body.count("water_bucket") < 1 {
        return fail("casting needs a lava bucket and a water bucket");
    }
    if body.count(temp) < plan.mould.len() as i32 {
        return fail("not enough blocks for the mould");
    }
    go_to(body, plan.stand)?;
    for &at in &plan.mould {
        body.place(temp, at)?;
    }
    // verify the mould: lava poured now must have nowhere to go
    let t = plan.target;
    if lava_reach(&*body, &[t], spread).len() != 1 {
        return fail("the mould is not closed");
    }
    pour(body, plan).map_err(|e| {
        let secured = secure_lava(body, plan, temp);
        std::io::Error::other(format!("{e}; {secured}"))
    })
}

/// Pour lava, then water, and take the water back.
fn pour(body: &mut dyn NetherBody, plan: &CastPlan) -> Result<()> {
    let t = plan.target;
    body.use_bucket("lava_bucket", plan.pour_lava.aim)?;
    if !body.wait_block(t, &|n| n == "lava", 20)? {
        return fail("the lava did not land in the mould");
    }
    body.use_bucket("water_bucket", plan.pour_water.aim)?;
    let cast = body.wait_block(t, &|n| n == "obsidian", 60);
    let above = t.offset(Face::Up);
    if is(&*body, above, "water") {
        let Some(aim) = fluid_aim(&*body, body.cell(), above) else { return fail("cannot see the water to take it back") };
        body.use_bucket("bucket", aim)?;
    }
    if !cast? {
        return fail("no obsidian formed");
    }
    Ok(())
}

/// How far from loose lava the bot gets.
const RETREAT: i32 = 5;

/// After a failed pour: take the water and the lava back (or cover the lava), then get away.
/// Says what became of the lava.
fn secure_lava(body: &mut dyn NetherBody, plan: &CastPlan, temp: &str) -> String {
    let t = plan.target;
    for p in [t.offset(Face::Up), t] {
        for fluid in ["water", "lava"] {
            if is(&*body, p, fluid) && body.count("bucket") > 0 {
                if let Some(aim) = fluid_aim(&*body, body.cell(), p) {
                    // best effort: what is left is checked below
                    let _ = body.use_bucket("bucket", aim);
                }
            }
        }
        if is(&*body, p, "lava") {
            let _ = body.place(temp, p);
        }
    }
    let left: Vec<BlockPos> = [t, t.offset(Face::Up)].into_iter().filter(|&p| is(&*body, p, "lava")).collect();
    let away = |c: Cell| (c.0 - t.x).abs().max((c.2 - t.z).abs()) >= RETREAT;
    let retreated = route(&*body, body.cell(), &away).is_some_and(|path| body.escape(&path).is_ok());
    let lava = if left.is_empty() { "lava secured".to_string() } else { format!("WARNING: LAVA LEFT at {left:?}") };
    format!("{lava}, {}", if retreated { "retreated" } else { "COULD NOT RETREAT" })
}

/// A safe cell from which `target` can be seen and reached, never on top of it.
pub fn dig_spot(body: &dyn NetherBody, target: BlockPos) -> Option<Vec<Cell>> {
    let solid = |p: BlockPos| !open(body, p) && !is(body, p, "lava");
    let goal = |c: Cell| {
        let on_or_in = c.0 == target.x && c.2 == target.z && c.1 + 2 > target.y;
        !on_or_in && eye_to_box(cell_feet(c), target) <= 4.5 && visible_face(&solid, eye(c), target).is_some()
    };
    route(body, body.cell(), &goal)
}

/// Walk to a safe spot and break `target`, if breaking it releases nothing.
pub fn mine(body: &mut dyn NetherBody, target: BlockPos) -> Result<()> {
    if !safe_to_dig(&*body, target) {
        return fail("digging there would release a fluid or drop loose blocks");
    }
    if is(&*body, target, "obsidian") {
        if !safe_obsidian(&*body, target) {
            return fail("this obsidian is not safe to mine");
        }
        if body.count("diamond_pickaxe") + body.count("netherite_pickaxe") < 1 {
            return fail("obsidian needs a diamond pickaxe");
        }
    }
    let Some(path) = dig_spot(&*body, target) else { return fail("no safe place to dig from") };
    body.walk(&path)?;
    if !safe_to_dig(&*body, target) {
        return fail("the surroundings changed");
    }
    body.dig(target)
}

/// Fetch nearby drops of `item` along safe routes only; unreachable ones are left.
pub fn pick_up(body: &mut dyn NetherBody, item: &str) -> Result<()> {
    for at in body.drops(item).into_iter().take(8) {
        let touches = |c: Cell| crate::survival::act::pickup::touches(cell_feet(c), at, 0.3);
        if let Some(path) = route(&*body, body.cell(), &touches) {
            body.walk(&path)?;
            // never true: this only waits the ticks a pickup takes
            body.wait_block(BlockPos::new(path[0].0, path[0].1, path[0].2), &|_| false, 12)?;
        }
    }
    Ok(())
}

/// Gathering leaves alone what the survival loop would ([`gather_refusal`]: protected cells,
/// anything not natural or next to a build) and every block that is part of or touches a portal.
fn may_gather(body: &dyn NetherBody, target: BlockPos) -> bool {
    let by_portal = (-1..=1).any(|x| (-1..=1).any(|y| (-1..=1).any(|z| is(body, at(target, x, y, z), "nether_portal"))));
    // obsidian standing like a frame (five or more of its ten places) may be an unlit portal
    let frame = is(body, target, "obsidian") && best_frame(body, &[target], 5).is_some();
    let names = |p| body.natural_name(p);
    !by_portal && !frame && body.block(target).is_none_or(|n| super::safety::piglin_forbids(n, &body.mobs_near(), &body.worn()).is_none()) && gather_refusal(&names, &|p| body.is_protected(p), target).is_none() && tree_refusal(&names, target).is_none()
}

/// Mine `blocks` until `count` more `item` are carried. Returns the blocks broken.
pub fn gather(body: &mut dyn NetherBody, blocks: &[&str], item: &str, count: u32) -> Result<u32> {
    let goal = body.count(item).saturating_add(count.min(2304) as i32);
    let limit = count.min(2304) * 4 + 16;
    let mut failed = std::collections::HashSet::new();
    let mut broken = 0;
    while body.count(item) < goal {
        if broken >= limit {
            return fail(format!("broke {broken} blocks without getting enough {item}"));
        }
        let mut dug = false;
        let found = body.find(blocks, 64);
        let untried: Vec<BlockPos> = found.into_iter().filter(|p| !failed.contains(p)).take(24).collect();
        for target in untried {
            if may_gather(&*body, target) && mine(body, target).is_ok() {
                dug = true;
                broken += 1;
                pick_up(body, item)?;
                break;
            }
            failed.insert(target);
        }
        if !dug {
            return fail(format!("no {item} can be mined safely here"));
        }
    }
    Ok(broken)
}

fn run_bridge_steps(body: &mut dyn NetherBody, steps: &[BridgeStep], forward: Face, item: &str) -> Result<()> {
    for step in steps {
        match *step {
            BridgeStep::Edge { cell, toward } => {
                let c = cell_feet(cell);
                let (dx, _, dz) = toward.offset();
                // the eye must be past the front face; 0.75 keeps the body on the deck block
                body.creep_to(Vec3::new(c.x + 0.75 * f64::from(dx), c.y, c.z + 0.75 * f64::from(dz)))?;
            }
            BridgeStep::Place { support, face, .. } => body.place_against(item, support, face)?,
            BridgeStep::Advance(cell) => {
                if !protected(&*body, cell, forward) {
                    return fail("refusing to step onto an unprotected segment");
                }
                body.creep_to(cell_feet(cell))?;
            }
        }
    }
    Ok(())
}

/// Build the planned bridge, sneaking the whole way. The rails at the start are placed
/// standing on the start cell.
pub fn bridge(body: &mut dyn NetherBody, steps: &[BridgeStep], forward: Face, item: &str) -> Result<()> {
    if body.count(item) < super::bridge::blocks_needed(steps) {
        return fail("not enough blocks to finish the bridge; not starting it");
    }
    let start = steps.iter().find_map(|s| match s {
        BridgeStep::Edge { cell, .. } => Some(*cell),
        _ => None,
    });
    let Some(start) = start else { return fail("the bridge plan has no steps") };
    let here = body.cell();
    if here.1 != start.1 || (here.0 - start.0).abs() + (here.2 - start.2).abs() > 1 {
        return fail("stand on or next to the start of the bridge first");
    }
    body.sneak(true)?;
    // the start is usually a ledge, so the last block to it is walked sneaking
    let result = body.creep_to(cell_feet(start)).and_then(|()| run_bridge_steps(body, steps, forward, item));
    let released = body.sneak(false);
    result.and(released)
}
