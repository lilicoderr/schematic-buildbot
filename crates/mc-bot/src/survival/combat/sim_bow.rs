//! Arrow flight for the simulator: the bot's arrows fly with vanilla drag and gravity, stop at
//! solid blocks and hit the first mob whose box they enter (mobs keep their last velocity).

use super::ranged::{launch_dir, DRAG, GRAVITY};
use super::sight::eye;
use super::sim::Sim;
use crate::world::{BlockPos, Vec3};

/// Index of the mob the arrow loosed along (`yaw`, `pitch`) hits.
pub fn loose(sim: &Sim, yaw: f32, pitch: f32) -> Option<usize> {
    let mut v = launch_dir(yaw, pitch, 3.0);
    let mut p = eye(sim.body.feet);
    for tick in 0..120 {
        let n = Vec3::new(p.x + v.x, p.y + v.y, p.z + v.z);
        for i in 1..=10 {
            let f = f64::from(i) / 10.0;
            let q = Vec3::new(p.x + (n.x - p.x) * f, p.y + (n.y - p.y) * f, p.z + (n.z - p.z) * f);
            if crate::survival::combat::grid::Grid::kind(&sim.grid, BlockPos::new(q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32)).is_solid() {
                return None;
            }
            let t = f64::from(tick) + f;
            for (k, a) in sim.mobs.iter().enumerate() {
                let m = &a.mob;
                let at = Vec3::new(m.pos.x + m.vel.x * t, m.pos.y, m.pos.z + m.vel.z * t);
                let r = m.half_width() + 0.3;
                if (q.x - at.x).abs() < r && (q.z - at.z).abs() < r && q.y > at.y - 0.1 && q.y < at.y + m.height() + 0.1 {
                    return Some(k);
                }
            }
        }
        p = n;
        v = Vec3::new(v.x * DRAG, v.y * DRAG - GRAVITY, v.z * DRAG);
    }
    None
}
