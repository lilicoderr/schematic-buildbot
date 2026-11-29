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

/// Walk out of a cloud, or `None` when standing clear.
pub fn avoid(grid: &dyn Grid, feet: Vec3, clouds: &[Cloud]) -> Option<EndAct> {
    if !in_cloud(feet, clouds) {
        return None;
    }
    way_out(grid, feet, clouds).map(|to| EndAct::Walk { to })
}

/// Raise the shield toward the soonest incoming fireball.
pub fn shield_fireball(feet: Vec3, projectiles: &[Projectile]) -> Option<EndAct> {
    cover_plan(projectiles, feet).first().map(|c| EndAct::Shield { face: c.from })
}
