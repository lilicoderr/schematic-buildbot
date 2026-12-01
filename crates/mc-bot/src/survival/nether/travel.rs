//! Going further than one route reaches: safe legs toward a goal, each planned again from the
//! blocks loaded by then. Lava lakes and ledges are walked around, never crossed; the journey
//! stops with an error where only a bridge or digging would help (it does neither by itself).

use super::body::NetherBody;
use super::route::{closest, route};
use crate::nav::Cell;
use crate::survival::act::error::{fail, Result};

/// Most legs of one journey (each covers at most the route radius).
pub const MAX_LEGS: u32 = 64;
/// Bridges tried on one journey.
const MAX_CROSSINGS: u32 = 6;
/// Legs in a row that may fail to get nearer than ever before.
const MAX_STALLED: u32 = 3;

/// A hook the caller runs between steps, e.g. to eat, flee or fight. An error stops the job.
pub type Guard<'a> = dyn FnMut(&mut dyn NetherBody) -> Result<()> + 'a;

pub fn no_guard(_: &mut dyn NetherBody) -> Result<()> {
    Ok(())
}

fn distance(a: Cell, b: Cell) -> i64 {
    let d = |x: i32, y: i32| i64::from(x).abs_diff(i64::from(y)) as i64;
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}

/// Cells walked between two looks for what flies at the bot.
pub const WATCH_EVERY: usize = 6;

/// Walk `path` in short stretches, answering threats (fireballs) between them.
/// `Ok(false)`: a dodge moved the bot off the route, so the caller plans again.
pub fn walk_watched(body: &mut dyn NetherBody, path: &[Cell]) -> Result<bool> {
    let mut from = 0;
    while from + 1 < path.len() {
        body.watch_threats()?;
        let to = (from + WATCH_EVERY).min(path.len() - 1);
        // a dodge may have moved the bot: plan the rest of the way again from where it stands
        if body.cell() != path[from] {
            return Ok(false);
        }
        body.walk(&path[from..=to])?;
        from = to;
    }
    Ok(true)
}

/// Walk until `arrived` holds, heading for `target`.
pub fn travel_until(body: &mut dyn NetherBody, target: Cell, arrived: &dyn Fn(Cell) -> bool, guard: &mut Guard) -> Result<()> {
    let mut record = distance(body.cell(), target);
    let mut stalled = 0;
    let mut crossings = 0;
    for _ in 0..MAX_LEGS {
        guard(body)?;
        let here = body.cell();
        if arrived(here) {
            return Ok(());
        }
        if let Some(path) = route(&*body, here, arrived) {
            if walk_watched(body, &path)? {
                return Ok(());
            }
            continue;
        }
        let Some(leg) = closest(&*body, here, &|c| distance(c, target)) else {
            if crossings < MAX_CROSSINGS && (body.cross_gap(target)? || body.row_over(target)?) {
                crossings += 1;
                continue;
            }
            return fail(format!("no safe way from {here:?} toward {target:?}"));
        };
        walk_watched(body, &leg)?;
        let now = distance(body.cell(), target);
        stalled = if now < record { 0 } else { stalled + 1 };
        record = record.min(now);
        if stalled >= 1 && crossings < MAX_CROSSINGS && (body.cross_gap(target)? || body.row_over(target)?) {
            // over the lava (or ravine) by a bridge, or the lake by a boat: the legs go on from the far side
            crossings += 1;
            stalled = 0;
            continue;
        }
        if stalled >= MAX_STALLED {
            return fail(format!("stopped getting nearer to {target:?}"));
        }
    }
    fail(format!("{target:?} is too far"))
}

pub fn travel(body: &mut dyn NetherBody, target: Cell, guard: &mut Guard) -> Result<()> {
    travel_until(body, target, &|c| c == target, guard)
}
