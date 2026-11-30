//! Bridgeable gaps: when the ground router finds no path (a lava sea in the Nether, a gap between
//! End islands) and the far side is in line, the planner picks a bridge: direction, length, the
//! speed (Max) and the shield while ghasts or skeletons shoot, if the blocks last.
use super::bridge::{blocks_needed, Mode, Opts};
use super::clutch::Dim;
use crate::survival::combat::grid::{Grid, Kind};
use crate::survival::combat::supply::BLOCK_RESERVE;
use crate::world::{BlockPos, Vec3};

/// Longest gap bridged in one go.
pub const MAX_GAP: i32 = 48;
/// Highest landing above the start that stairs climb to (two blocks a step).
pub const MAX_RISE: i32 = 20;
/// Highest drop onto ground that costs no health.
pub const MAX_DROP: i32 = 3;
/// Deepest drop onto water (Overworld only; the water must be two blocks deep).
pub const MAX_WATER_DROP: i32 = 16;

#[derive(Debug, Clone, Copy)]
pub struct Crossing {
    pub dir: (i32, i32),
    /// Cells bridged: the level run, then `rise` stair steps (each rises one block).
    pub n: i32,
    /// Stair steps at the end of the bridge (the last `rise` of the `n` cells).
    pub rise: i32,
    /// Blocks the landing lies lower (a step off the last block; at most MAX_DROP, or water).
    pub drop: i32,
    /// No far side in sight: a leg of a longer bridge, planned again from where it ends.
    pub blind: bool,
    /// Blocks allow a rail on the hazard side as well.
    pub rail: bool,
    /// The supporting cell of the landing, when one was seen.
    pub land: Option<BlockPos>,
    pub opts: Opts,
}

impl Crossing {
    /// The bridges to run in turn: `(cells, stairs up)`. The level run first, the stairs last.
    pub fn legs(&self) -> Vec<(i32, bool)> {
        [(self.n - self.rise, false), (self.rise, true)].into_iter().filter(|l| l.0 > 0).collect()
    }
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


fn axis_of(feet: Vec3, goal: Vec3) -> (i32, i32) {
    let (dx, dz) = (goal.x - feet.x, goal.z - feet.z);
    if dx.abs() >= dz.abs() { (if dx >= 0.0 { 1 } else { -1 }, 0) } else { (0, if dz >= 0.0 { 1 } else { -1 }) }
}

fn solid(grid: &dyn Grid, x: i32, y: i32, z: i32) -> bool {
    grid.kind(BlockPos::new(x, y, z)).is_solid()
}

fn landing(grid: &dyn Grid, x: i32, y: i32, z: i32) -> bool {
    solid(grid, x, y, z) && !solid(grid, x, y + 1, z) && !solid(grid, x, y + 2, z)
}

/// Landing heights relative to the start, nearest first: level, one down, one up, ...
fn offsets() -> impl Iterator<Item = i32> {
    std::iter::once(0).chain((1..=MAX_RISE.max(MAX_WATER_DROP)).flat_map(|d| [-d, d])).filter(|d| (-MAX_WATER_DROP..=MAX_RISE).contains(d))
}

/// Whether column `(x, z)` offers a landing `dy` above the support level `y`: ground with room
/// to stand, or (Overworld, a drop past MAX_DROP) water two blocks deep.
fn lands(grid: &dyn Grid, (x, y, z): (i32, i32, i32), dy: i32, dim: Dim) -> bool {
    let ly = y + dy;
    if dy < 0 && !(ly + 1..=y + 2).all(|yy| !solid(grid, x, yy, z)) {
        return false; // the body falls through these cells
    }
    if dy < -MAX_DROP {
        let water = |yy: i32| grid.kind(BlockPos::new(x, yy, z)) == Kind::Water;
        return dim == Dim::Overworld && water(ly) && water(ly - 1);
    }
    landing(grid, x, ly, z)
}

/// The geometry of a crossing before the block budget is checked.
struct Leg {
    dir: (i32, i32),
    n: i32,
    rise: i32,
    drop: i32,
    blind: bool,
    land: Option<BlockPos>,
}

fn build(Leg { dir, n, rise, drop, blind, land }: Leg, blocks: i32, threats: bool, dim: Dim) -> Result<Crossing, &'static str> {
    let need = blocks_needed(n - rise, false) + blocks_needed(rise, true);
    if blocks - need < BLOCK_RESERVE {
        return Err("not enough blocks for the gap");
    }
    let rail = dim == Dim::Nether && blocks - need - BLOCK_RESERVE >= n;
    Ok(Crossing { dir, n, rise, drop, blind, rail, land, opts: Opts { mode: Mode::Max, shield: threats, ..Opts::default() } })
}

/// A leg toward a far side that is out of sight (End only): the blocks must carry the bot past
/// the midpoint of what is left, else it would be stranded between the islands.
fn blind_leg(dir: (i32, i32), n_max: i32, far: i32, blocks: i32, threats: bool) -> Result<Crossing, &'static str> {
    let avail = blocks - BLOCK_RESERVE;
    if avail < far / 2 {
        return Err("blocks run out before the midpoint");
    }
    let n = n_max.min(avail);
    if n < 1 {
        return Err("the far side is not loaded");
    }
    build(Leg { dir, n, rise: 0, drop: 0, blind: true, land: None }, blocks, threats, Dim::End)
}

fn scan(grid: &dyn Grid, (x0, y, z0): (i32, i32, i32), dir: (i32, i32), far: i32, threats: bool, blocks: i32, dim: Dim) -> Result<Crossing, &'static str> {
    let diag = dir.0 != 0 && dir.1 != 0;
    let mut open = false;
    for k in 1..=MAX_GAP {
        let (x, z) = (x0 + dir.0 * k, z0 + dir.1 * k);
        let here = grid.kind(BlockPos::new(x, y, z));
        if here == Kind::Unknown {
            return if dim == Dim::End && far > k { blind_leg(dir, k - 1, far, blocks, threats) } else { Err("the far side is not loaded") };
        }
        open |= !here.is_solid();
        if !open {
            continue;
        }
        for dy in offsets() {
            if dy > 0 && (diag || k - 1 < dy) {
                continue;
            }
            if !lands(grid, (x, y, z), dy, dim) {
                continue;
            }
            // room for the stairs: no ceiling on the way up
            if dy > 0 && !(1..k).all(|j| (1..=dy + 2).all(|h| !solid(grid, x0 + dir.0 * j, y + h, z0 + dir.1 * j))) {
                continue;
            }
            if k == 1 && dy <= 0 {
                return Err("a ground path exists");
            }
            return build(Leg { dir, n: k - 1, rise: dy.max(0), drop: (-dy).max(0), blind: false, land: Some(BlockPos::new(x, y + dy, z)) }, blocks, threats, dim);
        }
    }
    if dim == Dim::End && far > MAX_GAP + 1 {
        return blind_leg(dir, MAX_GAP, far, blocks, threats);
    }
    Err("no far side within reach")
}

/// Plan a bridge from `feet` toward `goal` in the End (void: no water, long legs allowed).
pub fn plan(grid: &dyn Grid, feet: Vec3, goal: Vec3, ground_path: bool, threats: bool, blocks: i32) -> Result<Crossing, &'static str> {
    plan_in(grid, feet, goal, ground_path, threats, blocks, Dim::End)
}

/// Plan a bridge from `feet` toward `goal` when no ground path exists: level bridging, stairs up
/// to a higher far side (rise at most MAX_RISE), a step off onto a lower one (at most MAX_DROP,
/// or water in the Overworld), several blind legs over a wide End gap. `threats`: ghasts or
/// skeletons are about (raise the shield). Errors say why the gap is not bridged.
pub fn plan_in(grid: &dyn Grid, feet: Vec3, goal: Vec3, ground_path: bool, threats: bool, blocks: i32, dim: Dim) -> Result<Crossing, &'static str> {
    if ground_path {
        return Err("a ground path exists");
    }
    let o = (feet.x.floor() as i32, feet.y.floor() as i32 - 1, feet.z.floor() as i32);
    let far = (goal.x - feet.x).abs().max((goal.z - feet.z).abs()).round() as i32;
    let dir = direction(feet, goal);
    let first = scan(grid, o, dir, far, threats, blocks, dim);
    if dir.0 == 0 || dir.1 == 0 || first.as_ref().is_ok_and(|c| !c.blind) {
        return first;
    }
    // a diagonal cannot climb: the axis may find a higher far side
    match scan(grid, o, axis_of(feet, goal), far, threats, blocks, dim) {
        Ok(c) if !c.blind => Ok(c),
        _ => first,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::moves::bridge::{Act, Bridge, Stop};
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

    /// Run the planned legs in the sim (stairs at Speed).
    fn run_legs(s: &mut Sim, c: &Crossing) -> bool {
        for (n, up) in c.legs() {
            let opts = if up { Opts { mode: Mode::Speed, ..c.opts } } else { c.opts };
            let mut b = Bridge::new(opts, c.dir, up, n, s.blocks).unwrap();
            s.run(&mut b, 4000);
            if s.fell || b.stop() != Stop::Done {
                return false;
            }
        }
        true
    }

    fn island(s: &mut Sim, x: (i32, i32), support_y: i32) {
        s.grid.fill((x.0, support_y, -2), (x.1, support_y, 2), Kind::Solid);
    }

    #[test]
    fn a_far_side_five_higher_is_reached_with_stairs_and_no_fall() {
        let mut s = Sim::void(40);
        island(&mut s, (9, 14), Y + 4);
        let goal = Vec3::new(12.5, f64::from(Y + 5), 0.5);
        let c = plan(&s.grid, s.rig.body.feet, goal, false, false, s.blocks).unwrap();
        assert_eq!((c.rise, c.drop, c.n, c.land), (5, 0, 8, Some(BlockPos::new(9, Y + 4, 0))));
        assert_eq!(c.legs(), vec![(3, false), (5, true)]);
        assert!(run_legs(&mut s, &c), "fell {} feet {:?}", s.fell, s.rig.body.feet);
        assert!(s.rig.body.feet.y > f64::from(Y) + 3.5 && !s.fell);
        assert!(s.blocks >= BLOCK_RESERVE, "{} blocks left", s.blocks);
    }

    #[test]
    fn a_far_side_three_lower_is_a_step_off_with_no_damage() {
        let mut s = Sim::void(40);
        s.grid.fill((3, Y - 1, -2), (8, Y - 1, 2), Kind::Hazard);
        island(&mut s, (9, 14), Y - 4);
        let goal = Vec3::new(12.5, f64::from(Y - 3), 0.5);
        let c = plan(&s.grid, s.rig.body.feet, goal, false, false, s.blocks).unwrap();
        assert_eq!((c.rise, c.drop, c.n), (0, 3, 8));
        assert!(run_legs(&mut s, &c));
        let walk = Act { walk: (0.2, 0.0), ..Act::default() };
        for _ in 0..60 {
            s.apply(&walk);
            if s.rig.body.on_ground && s.rig.body.feet.y < f64::from(Y) - 2.5 {
                break;
            }
        }
        assert!(s.damage == 0.0 && s.rig.body.on_ground && s.rig.body.feet.y < f64::from(Y) - 2.5, "{:?} dmg {}", s.rig.body.feet, s.damage);
    }

    #[test]
    fn a_drop_past_three_needs_water_in_the_overworld() {
        let mut s = Sim::void(40);
        s.grid.fill((9, Y - 10, -2), (14, Y - 9, 2), Kind::Water);
        let goal = Vec3::new(12.5, f64::from(Y - 8), 0.5);
        let c = plan_in(&s.grid, s.rig.body.feet, goal, false, false, 40, Dim::Overworld).unwrap();
        assert_eq!((c.drop, c.n), (8, 8));
        assert!(plan_in(&s.grid, s.rig.body.feet, goal, false, false, 40, Dim::End).is_err());
    }

    #[test]
    fn a_wide_end_gap_is_bridged_in_legs_and_stops_short_of_the_midpoint() {
        let mut s = Sim::void(80);
        island(&mut s, (70, 76), Y - 1);
        let goal = Vec3::new(73.5, f64::from(Y), 0.5);
        let c = plan(&s.grid, s.rig.body.feet, goal, false, false, s.blocks).unwrap();
        assert!(c.blind && c.n == MAX_GAP);
        assert!(run_legs(&mut s, &c));
        let c2 = plan(&s.grid, s.rig.body.feet, goal, false, false, s.blocks).unwrap();
        assert!(!c2.blind && c2.land.is_some());
        assert!(run_legs(&mut s, &c2) && !s.fell);
        let far = Vec3::new(100.5, f64::from(Y), 0.5);
        assert_eq!(plan(&Sim::void(30).grid, Vec3::new(0.5, f64::from(Y), 0.5), far, false, false, 30).err(), Some("blocks run out before the midpoint"));
    }

    #[test]
    fn a_thirty_block_lava_sea_is_crossed_under_ghast_fire_without_a_fall() {
        let mut s = sea(30);
        let goal = Vec3::new(36.5, f64::from(Y), 0.5);
        let c = plan_in(&s.grid, s.rig.body.feet, goal, false, true, 80, Dim::Nether).unwrap();
        s.blocks = 80;
        assert_eq!((c.n, c.opts.shield, c.rail, c.drop), (32, true, true, 0));
        // fireballs in the air the whole way: the shield is up between placements
        let mut b = Bridge::new(c.opts, c.dir, false, c.n, s.blocks).unwrap();
        while b.stop() == Stop::Running && s.ticks < 4000 && !s.fell {
            let act = b.step(&s.rig, &s.grid, s.blocks, true);
            s.apply(&act);
        }
        assert!(b.stop() == Stop::Done && !s.fell && s.damage == 0.0, "fell {} stop {:?}", s.fell, b.stop());
        // no rail without the spare blocks
        let thin = plan_in(&sea(30).grid, Vec3::new(0.5, f64::from(Y), 0.5), goal, false, true, 40, Dim::Nether).unwrap();
        assert!(!thin.rail);
    }
}
