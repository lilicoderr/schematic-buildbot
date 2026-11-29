//! Keeping away from creepers: back along the way the bot came, or a block between.

use super::body::{Body, Fail, Res};
use super::care::{creeper_plan, retreat_cell, Creeper, Facts, CREEPER_GAP};
use crate::nav::Cell;

/// Blocks that can be put between the bot and a creeper.
const FILLERS: [&str; 4] = ["cobblestone", "dirt", "cobbled_deepslate", "netherrack"];
const STEPS: usize = 10;

fn gap(a: Cell, b: Cell) -> f64 {
    let d = |p: i32, q: i32| f64::from(p - q).powi(2);
    (d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)).sqrt()
}

fn nearest<B: Body>(body: &B) -> Option<(Cell, f64)> {
    let feet = body.feet();
    body.creepers().into_iter().map(|c| (c, gap(c, feet))).min_by(|a, b| a.1.total_cmp(&b.1))
}

/// What to do about the nearest creeper, from what the body knows.
pub fn plan_for<B: Body>(body: &B, trail: &[Cell]) -> Option<(Creeper, Cell)> {
    let (at, d) = nearest(body)?;
    let facts = Facts {
        health: body.health(),
        armor: body.armor_points(),
        shield: body.has_shield(),
        bow: body.has_bow(),
        gap: d,
        way_back: retreat_cell(trail, body.feet(), at).is_some(),
        blocks: FILLERS.iter().any(|f| body.count(f) > 0),
    };
    Some((creeper_plan(&facts), at))
}

/// Act on the plan; `Ok(true)` if the bot moved or built, so the loop looks around again.
/// `trail` is the way the bot came (oldest first); `sealed` the cell it last walled itself at.
pub fn keep_away<B: Body>(body: &mut B, trail: &mut Vec<Cell>, sealed: &mut Option<Cell>) -> Res<bool> {
    let Some((plan, at)) = plan_for(body, trail) else { return Ok(false) };
    let mut acted = false;
    if plan == Creeper::Retreat {
        for _ in 0..STEPS {
            let feet = body.feet();
            let Some((near, d)) = nearest(body) else { break };
            if d >= CREEPER_GAP + 1.0 {
                break;
            }
            let Some(back) = retreat_cell(trail, feet, near) else { break };
            match body.step(back) {
                Ok(()) => {
                    acted = true;
                    if let Some(i) = trail.iter().rposition(|c| *c == back) {
                        trail.truncate(i + 1);
                    }
                }
                Err(Fail::Soft(_)) => break,
                Err(e) => return Err(e),
            }
        }
        if acted && nearest(body).is_none_or(|n| n.1 >= CREEPER_GAP) {
            return Ok(true);
        }
    }
    if matches!(plan, Creeper::Retreat | Creeper::Seal) && *sealed != Some(body.feet()) {
        let toward = nearest(body).map_or(at, |n| n.0);
        match body.wall_off(toward) {
            Ok(()) => {
                *sealed = Some(body.feet());
                return Ok(true);
            }
            Err(Fail::Soft(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(acted)
}
