//! Bridgeable gaps: when the ground router finds no path (a lava sea in the Nether, a gap between
//! End islands) and the far side is in line, the planner picks a bridge: direction, length, the
//! speed (Max) and the shield while ghasts or skeletons shoot, if the blocks last.
use super::bridge::{Mode, Opts};
use crate::survival::combat::grid::{Grid, Kind};
use crate::survival::combat::supply::BLOCK_RESERVE;
use crate::world::{BlockPos, Vec3};

/// Longest gap bridged in one go.
pub const MAX_GAP: i32 = 48;

#[derive(Debug, Clone, Copy)]
pub struct Crossing {
    pub dir: (i32, i32),
    /// Blocks to place.
    pub n: i32,
    pub opts: Opts,
}

/// The direction toward `goal`: the dominant axis, or the diagonal when both are close.
pub fn direction(feet: Vec3, goal: Vec3) -> (i32, i32) {
    let (dx, dz) = (goal.x - feet.x, goal.z - feet.z);
    let (ax, az) = (dx.abs(), dz.abs());
    let (sx, sz) = (if dx >= 0.0 { 1 } else { -1 }, if dz >= 0.0 { 1 } else { -1 });
    if ax.min(az) >= 0.8 * ax.max(az) {
        (sx, sz)
    } else if ax > az {
        (sx, 0)
    } else {
        (0, sz)
    }
}

fn landing(grid: &dyn Grid, x: i32, y: i32, z: i32) -> bool {
    grid.kind(BlockPos::new(x, y, z)).is_solid() && !grid.kind(BlockPos::new(x, y + 1, z)).is_solid() && !grid.kind(BlockPos::new(x, y + 2, z)).is_solid()
}

/// Plan a bridge from `feet` toward `goal` when no ground path exists. `threats`: ghasts or
/// skeletons are about (raise the shield). Errors say why the gap is not bridged.
pub fn plan(grid: &dyn Grid, feet: Vec3, goal: Vec3, ground_path: bool, threats: bool, blocks: i32) -> Result<Crossing, &'static str> {
    if ground_path {
        return Err("a ground path exists");
    }
    let dir = direction(feet, goal);
    let (x0, y, z0) = (feet.x.floor() as i32, feet.y.floor() as i32 - 1, feet.z.floor() as i32);
    let mut open = false;
    for k in 1..=MAX_GAP {
        let (x, z) = (x0 + dir.0 * k, z0 + dir.1 * k);
        if grid.kind(BlockPos::new(x, y, z)) == Kind::Unknown {
            return Err("the far side is not loaded");
        }
        if !grid.kind(BlockPos::new(x, y, z)).is_solid() {
            open = true;
        } else if open && landing(grid, x, y, z) {
            let n = k - 1;
            // the blocks of the bridge and the reserve for a clutch on the way
            if blocks - n < BLOCK_RESERVE {
                return Err("not enough blocks for the gap");
            }
            return Ok(Crossing { dir, n, opts: Opts { mode: Mode::Max, shield: threats, ..Opts::default() } });
        }
    }
    Err("no far side within reach")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::moves::bridge::{Bridge, Stop};
    use crate::survival::moves::sim::{Sim, Y};

    fn sea(width: i32) -> Sim {
        let mut s = Sim::void(width + 6);
        s.grid.fill((3, Y - 1, -2), (3 + width - 1, Y - 1, 2), Kind::Hazard);
        s.grid.fill((3 + width, Y - 1, -2), (3 + width + 4, Y - 1, 2), Kind::Solid);
        s
    }

    #[test]
    fn a_lava_sea_is_bridged_in_max_mode_with_a_shield_under_fire() {
        let s = sea(10);
        let goal = Vec3::new(16.5, f64::from(Y), 0.5);
        let c = plan(&s.grid, s.rig.body.feet, goal, false, true, s.blocks).unwrap();
        assert_eq!((c.dir, c.n, c.opts.shield), ((1, 0), 12, true));
        assert!(c.opts.mode == Mode::Max);
    }

    #[test]
    fn the_planned_bridge_crosses_in_the_sim() {
        let mut s = sea(10);
        let goal = Vec3::new(16.5, f64::from(Y), 0.5);
        let c = plan(&s.grid, s.rig.body.feet, goal, false, false, s.blocks + 10).unwrap();
        s.blocks += 10;
        let mut b = Bridge::new(c.opts, c.dir, false, c.n, s.blocks).unwrap();
        s.run(&mut b, 2000);
        assert!(!s.fell && b.stop() == Stop::Done, "fell {} placed {}", s.fell, s.placed);
    }

    #[test]
    fn refusals_have_reasons() {
        let s = sea(10);
        let goal = Vec3::new(16.5, f64::from(Y), 0.5);
        assert_eq!(plan(&s.grid, s.rig.body.feet, goal, true, false, 64).err(), Some("a ground path exists"));
        assert_eq!(plan(&s.grid, s.rig.body.feet, goal, false, false, 5).err(), Some("not enough blocks for the gap"));
        let void = Sim::void(64);
        assert_eq!(plan(&void.grid, void.rig.body.feet, goal, false, false, 64).err(), Some("no far side within reach"));
    }
}
