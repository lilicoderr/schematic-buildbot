//! Line of sight, reach and the shield's front half circle.

use super::grid::Grid;
use super::mobs::Hostile;
use crate::world::{BlockPos, Vec3, EYE_HEIGHT};

/// The vanilla client's entity reach.
pub const REACH: f64 = 3.0;
/// Sight lines longer than this count as blocked, which also bounds the sampling loop.
const SIGHT_LIMIT: f64 = 64.0;

pub fn eye(feet: Vec3) -> Vec3 {
    Vec3::new(feet.x, feet.y + EYE_HEIGHT, feet.z)
}

/// No solid block on the segment from `a` to `b`.
pub fn clear(grid: &dyn Grid, a: Vec3, b: Vec3) -> bool {
    let length = a.dist(b);
    if !length.is_finite() || length > SIGHT_LIMIT {
        return false;
    }
    let steps = (length / 0.1).ceil().max(1.0) as u32;
    (0..=steps).all(|i| {
        let f = f64::from(i) / f64::from(steps);
        let at = |p: f64, q: f64| (p + (q - p) * f).floor() as i32;
        !grid.kind(BlockPos::new(at(a.x, b.x), at(a.y, b.y), at(a.z, b.z))).is_solid()
    })
}

/// A point of the mob's body that the eye at `feet` sees.
pub fn visible_point(grid: &dyn Grid, feet: Vec3, mob: &Hostile) -> Option<Vec3> {
    let e = eye(feet);
    aim_points(feet, mob).into_iter().find(|p| clear(grid, e, *p))
}

/// Points up the middle of the body, the one most level with the eye first.
fn aim_points(feet: Vec3, mob: &Hostile) -> [Vec3; 4] {
    let h = mob.height();
    let level = (eye(feet).y - mob.pos.y).clamp(h * 0.1, h * 0.9);
    [level, h * 0.6, h * 0.85, h * 0.3].map(|up| Vec3::new(mob.pos.x, mob.pos.y + up, mob.pos.z))
}

/// How far along the look ray from `e` to `aim` (a point inside the box) the mob's box begins.
pub fn ray_entry(e: Vec3, aim: Vec3, mob: &Hostile) -> f64 {
    let w = mob.half_width();
    let axes = [
        (e.x, aim.x, mob.pos.x - w, mob.pos.x + w),
        (e.y, aim.y, mob.pos.y, mob.pos.y + mob.height()),
        (e.z, aim.z, mob.pos.z - w, mob.pos.z + w),
    ];
    let enter = axes.iter().filter(|a| (a.1 - a.0).abs() > 1e-9).map(|&(o, t, lo, hi)| {
        let d = t - o;
        ((lo - o) / d).min((hi - o) / d)
    });
    enter.fold(0.0, f64::max) * e.dist(aim)
}

/// Whether `mob` sees the eye of a player at `feet`.
pub fn mob_sees(grid: &dyn Grid, mob: &Hostile, feet: Vec3) -> bool {
    let from = Vec3::new(mob.pos.x, mob.pos.y + mob.height() * 0.85, mob.pos.z);
    clear(grid, from, eye(feet))
}

/// Distance from the eye to the nearest point of the mob's box.
pub fn eye_distance(feet: Vec3, mob: &Hostile) -> f64 {
    let e = eye(feet);
    let w = mob.half_width();
    let near = Vec3::new(e.x.clamp(mob.pos.x - w, mob.pos.x + w), e.y.clamp(mob.pos.y, mob.pos.y + mob.height()), e.z.clamp(mob.pos.z - w, mob.pos.z + w));
    e.dist(near)
}

/// The point to aim at if a hit is legal now: within the client's reach and in sight.
pub fn hit_point(grid: &dyn Grid, feet: Vec3, mob: &Hostile) -> Option<Vec3> {
    if eye_distance(feet, mob) > REACH - 0.02 {
        return None;
    }
    // the ray the client would send must itself meet the box within reach
    let e = eye(feet);
    aim_points(feet, mob).into_iter().find(|&p| ray_entry(e, p, mob) <= REACH - 0.02 && clear(grid, e, p))
}

/// Whether a shield held with head yaw `yaw` blocks a source at `source`.
pub fn shield_covers(feet: Vec3, yaw: f32, source: Vec3) -> bool {
    let r = f64::from(yaw).to_radians();
    let (lx, lz) = (-r.sin(), r.cos());
    (source.x - feet.x) * lx + (source.z - feet.z) * lz > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::{Kind, TestGrid};

    fn zombie(x: f64, z: f64) -> Hostile {
        Hostile::new(1, 124, Vec3::new(x, 64.0, z)).unwrap()
    }

    #[test]
    fn no_hit_through_a_wall_or_beyond_reach() {
        let mut g = TestGrid::flat(64);
        let feet = Vec3::new(0.5, 64.0, 0.5);
        assert!(hit_point(&g, feet, &zombie(3.0, 0.5)).is_some());
        assert!(hit_point(&g, feet, &zombie(4.2, 0.5)).is_none());
        g.fill((1, 64, -2), (1, 66, 2), Kind::Solid);
        assert!(hit_point(&g, feet, &zombie(3.0, 0.5)).is_none());
    }

    #[test]
    fn the_aim_ray_itself_stays_within_vanilla_reach() {
        let g = TestGrid::flat(64);
        let feet = Vec3::new(0.5, 64.0, 0.5);
        let mut hits = 0;
        for i in 0..300 {
            let mut m = zombie(2.0 + f64::from(i) * 0.01, 0.5);
            for up in [-1.5, 0.0, 1.5] {
                m.pos.y = 64.0 + up;
                if let Some(aim) = hit_point(&g, feet, &m) {
                    assert!(ray_entry(eye(feet), aim, &m) <= REACH, "{m:?} {aim:?}");
                    hits += 1;
                }
            }
        }
        assert!(hits > 100);
    }

    #[test]
    fn absurd_distances_are_not_sampled_forever() {
        let g = TestGrid::flat(64);
        let a = Vec3::new(0.0, 65.0, 0.0);
        assert!(!clear(&g, a, Vec3::new(3.0e7, 65.0, 0.0)));
        assert!(!clear(&g, a, Vec3::new(f64::INFINITY, 65.0, 0.0)));
    }

    #[test]
    fn the_shield_covers_only_the_front_half() {
        let feet = Vec3::new(0.0, 64.0, 0.0);
        let (yaw, _) = crate::world::look_at(eye(feet), Vec3::new(10.0, 65.0, 0.0));
        assert!(shield_covers(feet, yaw, Vec3::new(5.0, 64.0, 3.0)));
        assert!(!shield_covers(feet, yaw, Vec3::new(-5.0, 64.0, 0.0)));
    }
}
