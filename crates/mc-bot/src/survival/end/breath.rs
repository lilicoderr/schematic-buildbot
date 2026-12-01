//! Dragon breath clouds (area_effect_cloud: ~1 heart per half second inside) and the dragon's
//! fireball (a shield stops it, the lingering cloud it leaves does not care).

use super::{void, Cloud, EndAct};
use crate::survival::combat::grid::Grid;
use crate::survival::combat::projectile::{cover_plan, Projectile};
use crate::world::Vec3;

/// Keep this far outside a cloud's edge (clouds grow while they linger).
pub const MARGIN: f64 = 1.5;

/// Inside or too near a cloud (feet level; the cloud is a flat disc about a block tall).
pub fn in_cloud(feet: Vec3, clouds: &[Cloud]) -> bool {
    clouds.iter().any(|c| (feet.y - c.pos.y).abs() < 2.0 && feet.horiz_dist(c.pos) < c.radius + MARGIN)
}

/// The nearest standing spot outside every cloud (and off the void edge), by ring search.
pub fn way_out(grid: &dyn Grid, feet: Vec3, clouds: &[Cloud]) -> Option<Vec3> {
    let mut best: Option<(f64, Vec3)> = None;
    for r in 1..=10 {
        for k in 0..16 {
            let a = f64::from(k) * std::f64::consts::TAU / 16.0;
            let p = Vec3::new(feet.x + a.cos() * f64::from(r), feet.y, feet.z + a.sin() * f64::from(r));
            if in_cloud(p, clouds) || !void::safe_stand(grid, p, void::EDGE_MARGIN) {
                continue;
            }
            if best.is_none_or(|(d, _)| f64::from(r) < d) {
                best = Some((f64::from(r), p));
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(_, p)| p)
}

/// Walk out of a cloud, or `None` when standing clear. No spot with the edge margin in reach (a
/// one-block bridge, a narrow end): step straight away from the cloud's centre instead, never into
/// the void, so a stationary bot does not sit in the breath.
pub fn avoid(grid: &dyn Grid, feet: Vec3, clouds: &[Cloud]) -> Option<EndAct> {
    if !in_cloud(feet, clouds) {
        return None;
    }
    way_out(grid, feet, clouds).map(|to| EndAct::Walk { to }).or_else(|| away_step(grid, feet, clouds))
}

/// One step of two blocks straight away from the nearest cloud that holds the bot, if the cell
/// there has floor and is no void column.
fn away_step(grid: &dyn Grid, feet: Vec3, clouds: &[Cloud]) -> Option<EndAct> {
    let c = clouds.iter().find(|c| (feet.y - c.pos.y).abs() < 2.0 && feet.horiz_dist(c.pos) < c.radius + MARGIN)?;
    let (dx, dz) = (feet.x - c.pos.x, feet.z - c.pos.z);
    let n = dx.hypot(dz);
    let (ux, uz) = if n < 1e-6 { (1.0, 0.0) } else { (dx / n, dz / n) };
    let to = Vec3::new(feet.x + ux * 2.0, feet.y, feet.z + uz * 2.0);
    if void::void_column(grid, to.x.floor() as i32, feet.y.floor() as i32, to.z.floor() as i32) {
        return None;
    }
    Some(EndAct::Walk { to })
}

/// Raise the shield toward the soonest incoming fireball.
pub fn shield_fireball(feet: Vec3, projectiles: &[Projectile]) -> Option<EndAct> {
    cover_plan(projectiles, feet).first().map(|c| EndAct::Shield { face: c.from })
}
