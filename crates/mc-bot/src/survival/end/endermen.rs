//! Never look at an enderman: the vanilla stare test (EnderMan.isLookingAtMe) and how to avoid it.

use crate::survival::combat::grid::Grid;
use crate::survival::combat::ranged::launch_dir;
use crate::survival::combat::sight::{clear, eye};
use crate::world::Vec3;

/// Enderman eye height above its feet.
const ENDERMAN_EYE: f64 = 2.55;
/// Beyond this an enderman is not looked at (aggro range of the stare test).
const RANGE: f64 = 64.0;

/// Vanilla: the angle test `dot > 1 - 0.025 / distance` on the normalised look vector against
/// the vector from the player's eye to the enderman's eye, and line of sight.
pub fn stares_at(grid: &dyn Grid, feet: Vec3, yaw: f32, pitch: f32, ender: Vec3, helmet: bool) -> bool {
    if helmet {
        return false;
    }
    let e = eye(feet);
    let t = Vec3::new(ender.x, ender.y + ENDERMAN_EYE, ender.z);
    let d = e.dist(t);
    if d < 0.01 || d > RANGE {
        return false;
    }
    let look = launch_dir(yaw, pitch, 1.0);
    let to = Vec3::new((t.x - e.x) / d, (t.y - e.y) / d, (t.z - e.z) / d);
    let dot = look.x * to.x + look.y * to.y + look.z * to.z;
    dot > 1.0 - 0.025 / d && clear(grid, e, t)
}

/// Any enderman stared at with this look.
pub fn any_stare(grid: &dyn Grid, feet: Vec3, yaw: f32, pitch: f32, enders: &[Vec3], helmet: bool) -> bool {
    enders.iter().any(|&m| stares_at(grid, feet, yaw, pitch, m, helmet))
}

/// The look to use: the wanted one, nudged away (down, then sideways) if it would stare at an
/// enderman. `None` when no nearby look is clean (look at the floor instead).
pub fn safe_look(grid: &dyn Grid, feet: Vec3, yaw: f32, pitch: f32, enders: &[Vec3], helmet: bool) -> (f32, f32) {
    if !any_stare(grid, feet, yaw, pitch, enders, helmet) {
        return (yaw, pitch);
    }
    for off in [4.0f32, 8.0, 16.0, 30.0] {
        for (dy, dp) in [(off, 0.0), (-off, 0.0), (0.0, off), (0.0, -off)] {
            let (y, p) = (yaw + dy, (pitch + dp).clamp(-90.0, 90.0));
            if !any_stare(grid, feet, y, p, enders, helmet) {
                return (y, p);
            }
        }
    }
    (yaw, 90.0)
}

/// Put the carved pumpkin on while an enderman is within sight and the helmet slot allows it
/// (it blocks the stare entirely but narrows the view; the bow aim then needs no nudging).
pub fn wants_pumpkin(grid: &dyn Grid, feet: Vec3, enders: &[Vec3], have_pumpkin: bool) -> bool {
    have_pumpkin && enders.iter().any(|m| {
        let e = eye(feet);
        feet.dist(*m) < 40.0 && clear(grid, e, Vec3::new(m.x, m.y + ENDERMAN_EYE, m.z))
    })
}
