//! Carrying out a [`FramePlan`]: the whole no-diamond route from an empty site to a frame of
//! cast obsidian, fetching lava (and water) between casts.

use super::body::NetherBody;
use super::cast_frame::{cast_site_is_clear, CastStep, FramePlan};
use super::frame::{inspect, Axis, Frame};
use super::hazard::safe_to_dig;
use super::lava::SPREAD_OVERWORLD;
use super::refill::{refill, Fluid, SourceBook};
use super::run;
use super::travel::{travel, Guard};
use super::world::View;
use crate::nav::Cell;
use crate::survival::act::error::{fail, Result};
use crate::world::BlockPos;

/// What must be carried before the first block is placed.
pub fn supplies_missing(plan: &FramePlan, count: &dyn Fn(&str) -> i32, temp: &str) -> Vec<String> {
    let mut out = Vec::new();
    if count(temp) < plan.temp_blocks {
        out.push(format!("{} {temp} (have {})", plan.temp_blocks, count(temp)));
    }
    let buckets = count("bucket") + count("water_bucket") + count("lava_bucket");
    if buckets < 2 {
        out.push("two buckets (one for water, one for lava)".into());
    }
    if count("flint_and_steel") < 1 {
        out.push("flint_and_steel".into());
    }
    out
}

/// Run the plan for `f`. `guard` is called before every step (for eating, fighting, stopping).
/// It stops at the first surprise and does not resume by itself.
pub fn cast_frame(
    body: &mut dyn NetherBody,
    f: &Frame,
    plan: &FramePlan,
    temp: &str,
    book: &mut SourceBook,
    guard: &mut Guard,
) -> Result<()> {
    let missing = supplies_missing(plan, &|item| body.count(item), temp);
    if !missing.is_empty() {
        return fail(format!("missing: {}", missing.join(", ")));
    }
    for (n, step) in plan.steps.iter().enumerate() {
        guard(body)?;
        let done = match step {
            CastStep::Stand(c) => travel(body, *c, guard),
            CastStep::Place { support, face } => body.place_against(temp, *support, *face),
            CastStep::Dig(at) if safe_to_dig(&*body, *at) => body.dig(*at),
            CastStep::Dig(at) => fail(format!("digging {at:?} would release a fluid")),
            // water first: it is usually carried already, and its trip needs the free bucket
            CastStep::Cast(c) => refill(body, book, Fluid::Water, guard)
                .and_then(|()| refill(body, book, Fluid::Lava, guard))
                .and_then(|()| run::cast(body, c, temp, SPREAD_OVERWORLD)),
        };
        if let Err(e) = done {
            return fail(format!("step {} of {}: {e}", n + 1, plan.steps.len()));
        }
    }
    if !inspect(&*body, f).missing.is_empty() {
        return fail("the frame is still incomplete");
    }
    Ok(())
}

/// The last step: light the finished frame from the ground in front of it.
pub fn light_cast_frame(body: &mut dyn NetherBody, f: &Frame) -> Result<()> {
    let spot = f.at(1, 0, 2);
    run::go_to(body, (spot.x, spot.y, spot.z))?;
    run::light(body, f, f.at(1, 0, 0))
}

/// A site fit for casting near `around`, in growing squares (bounded).
pub fn find_cast_site(v: &dyn View, around: Cell, radius: i32) -> Option<Frame> {
    for r in 0..=radius.min(16) {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs().max(dz.abs()) != r {
                    continue;
                }
                let origin = BlockPos::new(around.0 + dx, around.1, around.2 + dz);
                for (axis, front) in [(Axis::X, 1), (Axis::X, -1), (Axis::Z, 1), (Axis::Z, -1)] {
                    let f = Frame { origin, axis, front };
                    if cast_site_is_clear(v, &f) {
                        return Some(f);
                    }
                }
            }
        }
    }
    None
}
