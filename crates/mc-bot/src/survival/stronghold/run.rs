//! The stronghold job in order: eyes, two throws, the walk there (daylight preferred, with
//! throws again when close), the staircase down, the corridors, the portal. Every step fails
//! with a reason instead of guessing. **Not live-tested.**

use super::body::{StrongBody, LEG};
use super::eyes::{dives, first_leg, shortfall, EYE, TARGET};
use crate::survival::run::Outcome;
use super::triangulate::{estimate, next_throw_spot, ring_plausible, snap, throw_from_samples, Throw, MIN_SEPARATION};
use super::dig::{dir_toward, is_stronghold_block, pick_dir, Dir, DIRS, MAX_STEPS};
use super::portal_room::{fill_frames, find_room, Fill};
use crate::nav::Cell;
use crate::survival::nether::hazard::pos;
use crate::survival::nether::search::scan;
use crate::survival::act::error::{fail, Result};
use crate::survival::nether::world::View;
use crate::world::BlockPos;

/// Blocks sideways between the first two throws.
pub const THROW_GAP: f64 = MIN_SEPARATION + 50.0;
/// How far one walking leg aims, at most.
const LEG_BLOCKS: f64 = 48.0;
/// Estimates this far from every seed stronghold are not snapped.
pub const SNAP_TOLERANCE: f64 = 70.0;
const MAX_ROUNDS: u32 = 8;

#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Stronghold positions from the user's seed (empty without one).
    pub seed_strongholds: Vec<(i32, i32)>,
}

/// Ticks to wait until dawn (0 by day). Day is the first 12000 ticks of 24000.
pub fn ticks_to_dawn(day_time: i64) -> u32 {
    let t = day_time.rem_euclid(24000);
    if t < 12000 {
        0
    } else {
        (24000 - t) as u32
    }
}

/// The estimate after the throws so far: least squares, snapped to a seed stronghold if one
/// lies on every line. `None` while the lines do not cross usefully.
pub fn locate(throws: &[Throw], cfg: &Config) -> Option<(f64, f64)> {
    if let Some((x, z)) = snap(throws, &cfg.seed_strongholds, SNAP_TOLERANCE) {
        return Some((f64::from(x), f64::from(z)));
    }
    estimate(throws).map(|e| e.at)
}

/// Craft eyes up to `want` (blaze rods to powder first); what is still missing, as lines.
pub fn make_eyes(body: &mut dyn StrongBody, want: i32) -> Result<Vec<String>> {
    let s = shortfall(want, body.count(EYE), body.count("blaze_powder"), body.count("ender_pearl"), body.count("blaze_rod"));
    if s.rods > 0 {
        body.craft_powder(s.rods)?;
    }
    if s.craft > 0 {
        body.craft_eyes(s.craft)?;
    }
    let mut missing = Vec::new();
    if s.pearls > 0 {
        missing.push(format!("{} more ender_pearl", s.pearls));
    }
    if s.powder > 0 {
        missing.push(format!("{} more blaze_powder (or {} blaze_rod)", s.powder, (s.powder + 1) / 2));
    }
    Ok(missing)
}

/// [`make_eyes`] as a stage result.
pub fn eyes_outcome(body: &mut dyn StrongBody, want: u32) -> Outcome {
    match make_eyes(body, want as i32) {
        Ok(m) if m.is_empty() => Outcome::Done,
        Ok(m) => Outcome::NeedsPerson(m),
        Err(e) => Outcome::Stuck(e.to_string()),
    }
}

/// [`run`] as a stage result: done once the portal blocks stand.
pub fn portal_outcome(body: &mut dyn StrongBody, cfg: &Config) -> Outcome {
    portal_outcome_at(body, cfg).0
}

/// [`portal_outcome`], and where the digging in began.
pub fn portal_outcome_at(body: &mut dyn StrongBody, cfg: &Config) -> (Outcome, Option<Cell>) {
    match run(body, cfg) {
        Ok(f) if f.open() => (Outcome::Done, f.dive),
        Ok(f) => (Outcome::Stuck(format!("{} frames still empty, {} portal blocks", f.still_empty.len(), f.portal_blocks)), f.dive),
        Err(e) => (Outcome::Stuck(e.to_string()), None),
    }
}

/// Eyes up to [`TARGET`]; fewer than twelve cannot open a portal.
pub fn prepare_eyes(body: &mut dyn StrongBody) -> Result<()> {
    let missing = make_eyes(body, TARGET)?;
    let have = body.count(EYE);
    if have < super::eyes::FRAMES {
        return fail(format!("only {have} eyes of ender (need at least 12, want {TARGET}): {}", missing.join(", ")));
    }
    Ok(())
}

/// What a thrown eye showed.
#[derive(Debug, Clone, PartialEq)]
pub enum Thrown {
    Line(Throw),
    /// The eye sank: the stronghold is right below.
    Dive,
}

/// Throw an eye and pick it up again if it dropped (a broken one does not come back).
pub fn throw_once(body: &mut dyn StrongBody) -> Result<Thrown> {
    let positions = body.throw_eye()?;
    let throw = throw_from_samples(&first_leg(&positions, LEG));
    let sank = dives(&positions);
    body.collect_eyes()?;
    match (throw, sank) {
        (_, true) => Ok(Thrown::Dive),
        (Some(t), false) => Ok(Thrown::Line(t)),
        (None, false) => fail("the eye did not travel far enough to give a direction"),
    }
}

/// The ground cell to stand on at `(x, z)`: the highest solid block with two open above it.
pub fn ground_at(v: &dyn View, x: i32, z: i32, from_y: i32) -> Option<Cell> {
    for y in (-60..=from_y + 64).rev() {
        let name = v.block(BlockPos::new(x, y, z))?;
        if matches!(name, "water" | "lava") {
            return None;
        }
        let solid = !crate::survival::act::terrain::is_passable(name) && !name.ends_with("_leaves");
        if solid {
            let free = |dy| v.block(BlockPos::new(x, y + dy, z)).is_some_and(crate::survival::act::terrain::is_passable);
            return (free(1) && free(2)).then_some((x, y + 1, z));
        }
    }
    None
}

const LOAD_WAITS: u32 = 10;
/// A walk that cannot move closer is done when it is this near (blocks) the wanted distance.
const CLOSE_ENOUGH: f64 = 3.0;

/// Walk to within `within` blocks of `goal` in legs of about 48 blocks, waiting for daylight
/// while far away; shorter legs when the ground there is not loaded yet.
pub fn walk_toward(body: &mut dyn StrongBody, goal: (f64, f64), within: i32) -> Result<()> {
    let (mut bias, mut bias_hold) = (0.0_f64, 0);
    for _ in 0..400 {
        let here = body.cell();
        let (dx, dz) = (goal.0 - f64::from(here.0), goal.1 - f64::from(here.2));
        let dist = dx.hypot(dz);
        if dist <= f64::from(within) {
            return Ok(());
        }
        if let Some(t) = body.day_time() {
            if dist > 100.0 && ticks_to_dawn(t) > 0 {
                body.shelter(ticks_to_dawn(t))?;
                continue;
            }
        }
        // chunks still arriving (just joined, or fell a long way): give them a few seconds
        let mut any = false;
        let mut moved = false;
        let mut used = 0.0;
        for wait in 0..=LOAD_WAITS {
            if wait > 0 {
                body.pass(20)?;
            }
            // straight at the goal first; a lake or ravine in the way turns the leg aside, and the
            // turn is kept for a few legs so the walk goes round it instead of back into the bay
            for &turn in &turns(bias) {
                let Some(c) = leg_target(&*body, here, (dx, dz), dist, within, turn) else { continue };
                any = true;
                let tried = body.travel(c, 1);
                if std::env::var_os("STRONG_TRACE").is_some() {
                    eprintln!("leg from {here:?} turn {:.0} to {c:?}: {:?} now {:?}", turn.to_degrees(), tried.as_ref().map_err(|e| e.to_string()), body.cell());
                }
                match tried {
                    Ok(()) if body.cell() != here => {
                        moved = true;
                        used = turn;
                        break;
                    }
                    Ok(()) if dist <= f64::from(within) + CLOSE_ENOUGH => return Ok(()), // as near as the legs get
                    Ok(()) => {}
                    Err(e) if is_blocked(&e) => {}
                    Err(e) => return Err(e),
                }
            }
            if moved || any {
                break;
            }
        }
        if !any {
            return fail("the ground ahead is not loaded");
        }
        if moved {
            (bias, bias_hold) = if used == 0.0 || bias_hold >= 3 { (0.0, 0) } else { (used, bias_hold + 1) };
        }
        if !moved {
            if dist <= f64::from(within) + CLOSE_ENOUGH {
                return Ok(()); // the last block or two are not worth failing a long walk over
            }
            return fail(format!("stuck at {here:?} on the way to {goal:?}"));
        }
    }
    fail("the way is too long")
}

/// Angles to try for a leg, the turn that worked last first, then straight on, then wider.
fn turns(bias: f64) -> Vec<f64> {
    let mut v = vec![bias];
    for d in [0.0, 30.0, -30.0, 60.0, -60.0, 90.0, -90.0, 135.0, -135.0] {
        let r = f64::to_radians(d);
        if (r - bias).abs() > 1e-9 {
            v.push(r);
        }
    }
    v
}

/// A walk that found no way (not a death or a lost connection).
fn is_blocked(e: &std::io::Error) -> bool {
    let m = e.to_string();
    m.contains("no safe way") || m.contains("the walk ended at") || m.contains("stopped getting nearer") || m.contains("is too far")
}

/// The ground cell about `leg` blocks from `here`, `turn` radians off the line to the goal.
fn leg_target(v: &dyn View, here: Cell, (dx, dz): (f64, f64), dist: f64, within: i32, turn: f64) -> Option<Cell> {
    let (s, c) = turn.sin_cos();
    let (ux, uz) = ((dx * c - dz * s) / dist, (dx * s + dz * c) / dist);
    for leg in [LEG_BLOCKS, 32.0, 16.0, 8.0] {
        let step = if turn == 0.0 { leg.min(dist - f64::from(within)).max(1.0) } else { leg };
        let (x, z) = (here.0 + (ux * step).round() as i32, here.2 + (uz * step).round() as i32);
        if let Some(c) = ground_at(v, x, z, here.1) {
            return Some(c);
        }
    }
    None
}

/// Two throws far apart, then more when close, until the throw over the stronghold dives.
/// Returns the block position to dig down at.
pub fn find_spot(body: &mut dyn StrongBody, cfg: &Config) -> Result<(i32, i32)> {
    prepare_eyes(body)?;
    let Thrown::Line(first) = throw_once(body)? else { return Ok((body.cell().0, body.cell().2)) };
    let mut throws = vec![first];
    let mut est = None;
    for attempt in 0..3 {
        let spot = next_throw_spot(&throws[0], THROW_GAP * f64::from(attempt + 1), attempt % 2 == 0);
        walk_toward(body, spot, 2)?;
        match throw_once(body)? {
            Thrown::Dive => return Ok((body.cell().0, body.cell().2)),
            Thrown::Line(t) => throws.push(t),
        }
        est = locate(&throws, cfg);
        if est.is_some() {
            break;
        }
    }
    let Some(mut est) = est else { return fail("the throw lines never crossed usefully") };
    if !ring_plausible(est) {
        return fail(format!("{est:?} is not in any stronghold ring: bad throws"));
    }
    for _ in 0..MAX_ROUNDS {
        let here = body.cell();
        let dist = (est.0 - f64::from(here.0)).hypot(est.1 - f64::from(here.2));
        let within = if dist <= 30.0 { 3 } else { ((dist * 0.4) as i32).max(12) };
        walk_toward(body, est, within)?;
        match throw_once(body)? {
            Thrown::Dive => return Ok((body.cell().0, body.cell().2)),
            Thrown::Line(t) => throws.push(t),
        }
        est = locate(&throws, cfg).unwrap_or(est);
    }
    fail("did not get over the stronghold in time")
}

/// Stronghold masonry within `radius` of `c` (nearest first), as loaded.
pub fn masonry_near(v: &dyn View, c: Cell, radius: i32) -> Vec<BlockPos> {
    let mut found = scan(v, c, radius, (c.1 - radius, c.1 + radius), &|_, n| is_stronghold_block(n) && !n.starts_with("infested_"));
    found.sort_by_key(|p| (p.x - c.0).abs() + (p.y - c.1).abs() + (p.z - c.2).abs());
    found
}

/// One dug step; the direction taken and the names of what was broken, `None` when every
/// direction is unsafe.
fn step_to(body: &mut dyn StrongBody, dir: Dir, drop: i32) -> Result<Option<(Dir, Vec<&'static str>)>> {
    let feet = pos(body.cell());
    let Some((d, cells)) = pick_dir(&*body, feet, dir, drop) else { return Ok(None) };
    let names: Vec<&'static str> = cells.iter().filter_map(|&c| body.block(c)).collect();
    for &c in &cells {
        body.dig(c)?;
    }
    let (x, z) = (feet.x + d.0, feet.z + d.1);
    let top = feet.y - drop;
    // after breaking in from above, the floor may be a few blocks lower: step on, then fall to it
    let low = super::dig::settle(&*body, x, z, top).unwrap_or(top);
    let from = body.cell();
    if low < top {
        body.walk(&[from, (x, top, z), (x, low, z)])?;
    } else {
        body.walk(&[from, (x, top, z)])?;
    }
    Ok(Some((d, names)))
}

/// From the surface, stairs down in one direction (turning at hazards), then a level tunnel
/// to the first masonry; done once a masonry block was broken through.
pub fn dig_in(body: &mut dyn StrongBody) -> Result<()> {
    let mut dir = DIRS[0];
    for _ in 0..MAX_STEPS {
        let here = body.cell();
        let masonry = masonry_near(&*body, here, 6).first().copied();
        let (drop, aim) = match masonry {
            Some(m) => {
                let toward = dir_toward(pos(here), m);
                (i32::from(m.y < here.1), if toward == (0, 0) { dir } else { toward })
            }
            None => (1, dir),
        };
        let Some((taken, broken)) = step_to(body, aim, drop)? else { return fail("no safe way to dig on") };
        dir = taken;
        if broken.iter().any(|n| is_stronghold_block(n)) {
            return Ok(());
        }
    }
    fail("dug too long without finding the stronghold")
}

/// The whole job from the first eye to the open portal. Eyes left over are kept in the pack.
pub fn run(body: &mut dyn StrongBody, cfg: &Config) -> Result<Fill> {
    find_spot(body, cfg)?;
    let dive = body.cell();
    dig_in(body)?;
    find_room(body)?;
    let mut fill = fill_frames(body)?;
    fill.dive = Some(dive);
    Ok(fill)
}
