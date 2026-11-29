//! The fall-recovery hook of the fight loop: when a blow carries the bot into the air over a
//! drop of 4 blocks or more, the void or lava, the clutch planner takes over for the tick.
use super::body::Body;
use super::fighter::Fighter;
use super::grid::{Grid, Kind};
use crate::survival::act::error::Result;
use crate::survival::moves::clutch::MIN_FALL;
use crate::survival::moves::live::clutch_tick;
use crate::world::BlockPos;

/// How far down the column is looked at (a void has nothing within this).
const SCAN: i32 = 80;

/// Airborne over a fall worth a clutch: a drop of `MIN_FALL` or more, lava or fire, or no floor.
pub fn hazard_fall(grid: &dyn Grid, b: &Body) -> bool {
    if b.on_ground {
        return false;
    }
    let (x, z) = (b.feet.x.floor() as i32, b.feet.z.floor() as i32);
    let top = (b.feet.y - 1e-6).floor() as i32;
    for y in (top - SCAN..=top).rev() {
        match grid.kind(BlockPos::new(x, y, z)) {
            Kind::Air => {}
            Kind::Water => return false,
            Kind::Hazard => return true,
            _ => return b.feet.y - f64::from(y + 1) >= MIN_FALL,
        }
    }
    true
}

impl Fighter {
    /// One tick of clutching when knocked into a hazardous fall. Returns whether a tick was used.
    pub fn clutch_if_falling(&mut self) -> Result<bool> {
        let hazard = {
            let grid = super::world_grid::WorldGrid::new(self.hands.client.ver.tables, &self.hands.client.chunks, self.body.feet);
            hazard_fall(&grid, &self.body)
        };
        if !hazard {
            self.recovery = Default::default();
            return Ok(false);
        }
        if self.recovery.fell_from < self.body.feet.y {
            self.recovery.fell_from = self.body.feet.y;
        }
        let mut rec = std::mem::take(&mut self.recovery);
        let r = clutch_tick(self, &mut rec, self.dim);
        self.recovery = rec;
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::moves::bridge::Act;
    use crate::survival::moves::clutch::{Dim, Kit};
    use crate::survival::moves::knock::Recovery;
    use crate::survival::moves::sim::{Sim, Y};
    use crate::world::Vec3;
    use super::super::grid::TestGrid;

    /// A ledge over a ground `drop` blocks below (or lava), a blow off it, the hook's gate and the
    /// planner each tick.
    fn knocked(floor: i32, lava: bool) -> Sim {
        let mut s = Sim::void(8);
        s.grid = TestGrid::flat(floor);
        s.grid.fill((-2, Y - 1, -2), (2, Y - 1, 2), Kind::Solid);
        if lava {
            s.grid.fill((-20, floor, -20), (20, floor, 20), Kind::Hazard);
        }
        s.rig.body.feet = Vec3::new(2.5, f64::from(Y), 0.5);
        s.knock(Vec3::new(0.5, 0.36, 0.0));
        let mut rec = Recovery { fell_from: f64::from(Y), level: Y - 1, ..Recovery::default() };
        for _ in 0..80 {
            if hazard_fall(&s.grid, &s.rig.body) {
                if let Some((act, c)) = rec.step(&s.grid, &s.rig, Dim::Overworld, Kit { blocks: 8, ..Kit::default() }) {
                    s.clutch(c, Dim::Overworld);
                    s.apply(&act);
                    continue;
                }
            }
            s.apply(&Act::default());
        }
        s
    }

    #[test]
    fn a_blow_off_a_high_ledge_is_clutched_without_fall_damage() {
        let s = knocked(Y - 12, false);
        assert!(s.damage < 1e-9 && s.placed >= 1, "damage {} placed {}", s.damage, s.placed);
    }

    #[test]
    fn a_blow_over_lava_is_clutched() {
        let s = knocked(Y - 6, true);
        assert!(s.rig.body.feet.y > f64::from(Y - 6) + 0.5 && s.placed >= 1, "{:?}", s.rig.body.feet);
    }

    #[test]
    fn short_drops_and_water_are_left_alone() {
        let g = TestGrid::flat(Y - 3);
        let air = |y: f64| Body { feet: Vec3::new(0.5, y, 0.5), vel: Vec3::new(0.0, -0.3, 0.0), on_ground: false };
        assert!(!hazard_fall(&g, &air(f64::from(Y))));
        let deep = TestGrid::flat(Y - 12);
        assert!(hazard_fall(&deep, &air(f64::from(Y))));
        let mut w = TestGrid::flat(Y - 12);
        w.fill((0, Y - 12, 0), (0, Y - 1, 0), Kind::Water);
        assert!(!hazard_fall(&w, &air(f64::from(Y))));
        assert!(!hazard_fall(&deep, &Body { on_ground: true, ..air(f64::from(Y)) }));
    }
}
