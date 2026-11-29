//! Bridge planner: each tick it turns what the bot sees into one [`Act`] (a move, a sneak, a jump
//! and at most one placement). Three speeds: `Safe` (sneak at the edge), `Speed` (walk, sneak
//! only on the edge tick) and `Max` (sprint, place the instant the eye passes the face plane;
//! optionally with jumps, "telly"). Any refused placement drops to `Safe`; the body never leaves
//! the support, so a refusal costs time, not a fall.
use super::phys::{click_point, Rig, SNEAK_STEP};
use crate::motion::{SPRINT_STEP, WALK_STEP};
use crate::survival::combat::body::BLOCKING_STEP;
use crate::survival::combat::grid::Grid;
use crate::world::{BlockPos, Face, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode { Safe, Speed, Max }

#[derive(Debug, Clone, Copy)]
pub struct Opts {
    pub mode: Mode,
    pub telly: bool,
    pub shield: bool,
    /// The anti-cheat servers want 4 ticks between right clicks; vanilla servers do not care.
    pub respect_client_cooldown: bool,
    /// Ticks to wait for a placed block to show before the placement counts as refused.
    pub wait: u32,
}
impl Default for Opts {
    fn default() -> Opts { Opts { mode: Mode::Safe, telly: false, shield: false, respect_client_cooldown: false, wait: 2 } }
}

/// What the bot does this tick.
#[derive(Debug, Clone, Default)]
pub struct Act {
    pub walk: (f64, f64),
    pub jump: bool,
    pub sneak: bool,
    pub block: bool,
    pub place: Option<(BlockPos, Face)>,
    pub aim: Option<Vec3>,
    /// The placement is sent before the position packet (a clutch from where the bot is now).
    pub first: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop { Running, Done, NoBlocks }

#[derive(Debug, Clone)]
pub struct Bridge {
    pub opts: Opts,
    pub dir: (i32, i32),
    pub up: bool,
    pub left: i32,
    pub placed: i32,
    pub refused: u32,
    pub fell_back: bool,
    pub tick: u32,
    /// Progress along the path (the support cell's) where the bridge is done.
    pub goal: Option<i32>,
    pub finished: bool,
    last_place: i64,
    pending: Option<(BlockPos, u32)>,
}

/// Blocks a bridge of `n` cells needs (stairs up need two per step).
pub fn blocks_needed(n: i32, up: bool) -> i32 { if up { 2 * n } else { n } }

impl Bridge {
    /// Refuses to start without enough blocks.
    pub fn new(opts: Opts, dir: (i32, i32), up: bool, n: i32, blocks: i32) -> Result<Bridge, String> {
        if dir == (0, 0) || dir.0.abs() > 1 || dir.1.abs() > 1 || (up && dir.0 != 0 && dir.1 != 0) {
            return Err("direction must be one axis (or a diagonal on the level)".into());
        }
        if blocks < blocks_needed(n, up) {
            return Err(format!("{blocks} blocks, {} needed", blocks_needed(n, up)));
        }
        Ok(Bridge { opts, dir, up, left: n, placed: 0, refused: 0, fell_back: false, tick: 0, goal: None, finished: false, last_place: -100, pending: None })
    }
    pub fn stop(&self) -> Stop { if self.finished { Stop::Done } else { Stop::Running } }
    pub fn progress(&self, c: BlockPos) -> i32 { c.x * self.dir.0 + c.z * self.dir.1 }
}

pub fn stand_cell(feet: Vec3) -> BlockPos {
    BlockPos::new(feet.x.floor() as i32, (feet.y - 1e-6).floor() as i32 - 1, feet.z.floor() as i32)
}
fn face_of(d: (i32, i32)) -> Face {
    match d { (1, _) => Face::East, (-1, _) => Face::West, (_, 1) => Face::South, _ => Face::North }
}

impl Bridge {
    /// The next cell of the path from stand cell `s`: straight on, or alternating x and z for a
    /// diagonal (each step orthogonal, so it always has a face to be placed against).
    fn next_of(&self, s: BlockPos) -> (BlockPos, Face) {
        let (dx, dz) = self.dir;
        let step = if dx != 0 && dz != 0 { if (s.x * dx + s.z * dz).rem_euclid(2) == 0 { (dx, 0) } else { (0, dz) } } else { (dx, dz) };
        (BlockPos::new(s.x + step.0, s.y, s.z + step.1), face_of(step))
    }

    /// The solid cell the bot stands on: under its centre, or (past the edge) the one it came from.
    fn support_cell(&self, grid: &dyn Grid, feet: Vec3) -> BlockPos {
        let c = stand_cell(feet);
        if grid.kind(c).is_solid() {
            return c;
        }
        let (dx, dz) = self.dir;
        [BlockPos::new(c.x - dx, c.y, c.z), BlockPos::new(c.x, c.y, c.z - dz)].into_iter().find(|p| grid.kind(*p).is_solid()).unwrap_or(c)
    }

    /// One tick. `blocks` is the stack in hand, `arrows` whether arrows are coming.
    pub fn step(&mut self, rig: &Rig, grid: &dyn Grid, blocks: i32, arrows: bool) -> Act {
        self.tick += 1;
        let feet = rig.body.feet;
        let s = self.support_cell(grid, feet);
        let mut act = Act { sneak: true, ..Act::default() };
        if let Some((cell, age)) = self.pending {
            if grid.kind(cell).is_solid() {
                self.pending = None;
                self.placed += 1;
                self.left -= 1;
            } else if age >= self.opts.wait {
                self.pending = None;
                self.refused += 1;
                self.fell_back = true;
                self.opts.mode = Mode::Safe;
            } else {
                self.pending = Some((cell, age + 1));
                return act; // stand still on the support until the block shows
            }
        }
        let goal = *self.goal.get_or_insert(self.progress(s) + self.left);
        self.finished |= self.progress(s) >= goal && grid.kind(s).is_solid();
        if self.finished || blocks <= 0 {
            return act;
        }
        let (mut target, mut face) = self.next_of(s);
        let mut support = s;
        // stairs up: a block ahead on this level (against the side of the one stood on), then the
        // next stair on top of it (from standing back), then a jump onto that
        let mut stair = false;
        if self.up {
            let g = BlockPos::new(target.x, s.y + 1, target.z);
            if grid.kind(target).is_solid() {
                (support, target, face, stair) = (target, g, Face::Up, true);
            }
        }
        let n = Vec3::new(f64::from(face.offset().0), 0.0, f64::from(face.offset().2));
        let grounded = rig.body.on_ground;
        let tgt_solid = grid.kind(target).is_solid();
        let goal = if stair && !tgt_solid {
            Vec3::new(f64::from(s.x) + 0.5, feet.y, f64::from(s.z) + 0.5)
        } else if tgt_solid {
            Vec3::new(f64::from(target.x) + 0.5, feet.y, f64::from(target.z) + 0.5)
        } else {
            let k = if self.opts.mode == Mode::Max { 1.0 } else { 0.78 };
            Vec3::new(f64::from(s.x) + 0.5 + n.x * k, feet.y, f64::from(s.z) + 0.5 + n.z * k)
        };
        let max_step = match self.opts.mode { Mode::Safe => SNEAK_STEP, Mode::Speed => WALK_STEP, Mode::Max => SPRINT_STEP };
        let slow = self.opts.shield && arrows;
        let stride = if slow { BLOCKING_STEP } else { max_step };
        let (dx, dz) = (goal.x - feet.x, goal.z - feet.z);
        let d = dx.hypot(dz);
        let go = stride.min(d);
        act.walk = if d < 1e-9 { (0.0, 0.0) } else { (dx / d * go, dz / d * go) };
        // sneak when the plain step would leave the support (the edge tick), or always in Safe
        let mut probe = *rig;
        probe.sneak = false;
        probe.step(grid, act.walk, false);
        let off = !probe.body.on_ground && grounded;
        act.sneak = self.opts.mode == Mode::Safe || off || self.pending.is_some();
        let mut after = *rig;
        after.sneak = act.sneak;
        after.step(grid, act.walk, false);
        // the place packet follows the position packet: the eye is where the bot ends up
        let cool = self.opts.respect_client_cooldown && i64::from(self.tick) - self.last_place < 4;
        if !tgt_solid && !cool {
            if let Some(p) = click_point(grid, after.eye(), after.body.feet, support, face) {
                act.place = Some((support, face));
                act.aim = Some(p);
                self.last_place = i64::from(self.tick);
                self.pending = Some((target, 0));
            }
        }
        // blocking with the shield and placing take turns: a tick that places is not a blocking one
        act.block = slow && act.place.is_none();
        let hop = self.up && stair && tgt_solid && grounded && (goal.x - feet.x).hypot(goal.z - feet.z) < 1.0;
        act.jump = hop || self.opts.telly && self.opts.mode == Mode::Max && grounded && !tgt_solid && !off;
        act
    }
}
