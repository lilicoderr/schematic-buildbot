//! Sidestepping and jumping out of arrows. Every arrow that will pass the bot is predicted tick
//! by tick (in flight: tracked position and velocity; an archer still drawing: its aim at the
//! spot where the bot will be when it looses, at the vanilla launch speed). Candidate moves
//! (a direction held for the window, with an optional jump at some tick) are run through the
//! real [`Body`]; the one that keeps the bot's hit box (0.6 x 1.8) farthest from every arrow, with
//! legal footing, wins. Pure: the caller walks the first step of it.

use super::body::Body;
use super::field::standable;
use super::grid::{Grid, Kind};
use super::mobs::{BOW_DRAW_TICKS, BOW_RANGE};
use super::projectile::Projectile;
use super::survive::archers_on;
use super::view::{Memory, View};
use crate::motion::SPRINT_STEP;
use crate::nav::feet_cell;
use crate::world::{BlockPos, Vec3};

/// Ticks looked ahead.
pub const WINDOW: usize = 24;
/// Half-width of the bot plus the arrow: an arrow closer than this to the axis hits.
const REACH: f64 = 0.55;
/// Clearance (blocks) wanted from an arrow already in flight; arrows still to be loosed also fly
/// with the vanilla spread, so they get a wider margin.
pub const MARGIN: f64 = 0.3;
const MARGIN_UNLOOSED: f64 = 0.45;
const SPEED: f64 = 1.6;
const DIRS: usize = 16;
/// Jump at these ticks of the window (None: stay on the ground).
const JUMPS: [Option<usize>; 6] = [None, Some(0), Some(1), Some(2), Some(3), Some(4)];

/// One move: a direction held, a jump at tick `jump`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    pub dir: Option<usize>,
    pub jump: Option<usize>,
}

/// What the dodge decides this tick: the step to take (blocks), whether to jump now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub walk: (f64, f64),
    pub jump: bool,
    pub clearance: f64,
}

/// The option "dodge before block": on by default.
#[derive(Debug, Clone, Copy)]
pub struct DodgeFirst(pub bool);

impl Default for DodgeFirst {
    fn default() -> Self {
        DodgeFirst(true)
    }
}

/// An arrow still to come: its positions are filled in per candidate when it is not loosed yet.
enum Threat {
    Flying(Vec<Vec3>),
    Drawing { from: Vec3, loosed_at: usize },
}

fn flight(p: &Projectile) -> Vec<Vec3> {
    let (mut pos, mut vel) = (p.pos, p.vel);
    let mut out = vec![pos];
    for _ in 0..WINDOW {
        pos = Vec3::new(pos.x + vel.x, pos.y + vel.y, pos.z + vel.z);
        let drag = if p.kind == super::projectile::Kind::Fireball { 1.0 } else { 0.99 };
        let g = if p.kind == super::projectile::Kind::Fireball { 0.0 } else { 0.05 };
        vel = Vec3::new(vel.x * drag, vel.y * drag - g, vel.z * drag);
        out.push(pos);
    }
    out
}

/// The path an archer's arrow takes when it is loosed at `target`.
pub fn launched(from: Vec3, target: Vec3) -> Vec<Vec3> {
    let pos = Vec3::new(from.x, from.y + 1.64, from.z);
    let (dx, dz) = (target.x - pos.x, target.z - pos.z);
    let dy = target.y + 0.6 - pos.y + dx.hypot(dz) * 0.2;
    let k = SPEED / (dx * dx + dy * dy + dz * dz).sqrt().max(1e-9);
    flight(&Projectile { id: 0, kind: super::projectile::Kind::Arrow, pos, vel: Vec3::new(dx * k, dy * k, dz * k) })
}

/// Distance (blocks) by which the segment `a`..`b` misses a bot standing at `feet`; negative: hit.
fn miss(a: Vec3, b: Vec3, feet: Vec3) -> f64 {
    let mut best = f64::MAX;
    for i in 1..=4 {
        let f = f64::from(i) / 4.0;
        let q = Vec3::new(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f, a.z + (b.z - a.z) * f);
        let h = (q.x - feet.x).abs().max((q.z - feet.z).abs()) - REACH;
        let v = (feet.y - 0.25 - q.y).max(q.y - (feet.y + 2.05));
        best = best.min(h.max(v));
    }
    best
}

/// Smallest miss of every threat along the bot's `track` (its position after each tick).
fn clearance(threats: &[Threat], track: &[Vec3]) -> f64 {
    let mut worst = f64::MAX;
    for th in threats {
        let (path, shift, pad) = match th {
            Threat::Flying(p) => (p.clone(), 0, 0.0),
            Threat::Drawing { from, loosed_at } => {
                let at = track[(*loosed_at).saturating_sub(1).min(track.len() - 1)];
                (launched(*from, at), *loosed_at, MARGIN_UNLOOSED - MARGIN)
            }
        };
        for (t, feet) in track.iter().enumerate() {
            let k = t + 1;
            if k <= shift || k - shift >= path.len() {
                continue;
            }
            worst = worst.min(miss(path[k - shift - 1], path[k - shift], *feet) - pad);
        }
    }
    worst
}

fn unit(i: usize) -> (f64, f64) {
    let a = i as f64 / DIRS as f64 * std::f64::consts::TAU;
    (a.cos(), a.sin())
}

/// The bot's track for a move, or None when it ends somewhere it must not (void, lava, a mob).
fn run(v: &View, m: Move) -> Option<Vec<Vec3>> {
    let mut body = Body { feet: v.feet, vel: Vec3::new(0.0, 0.0, 0.0), on_ground: true };
    let walk = m.dir.map_or((0.0, 0.0), |d| (unit(d).0 * SPRINT_STEP, unit(d).1 * SPRINT_STEP));
    let mut track = Vec::with_capacity(WINDOW);
    for t in 0..WINDOW {
        body.step(v.grid, walk, m.jump == Some(t));
        let c = feet_cell(body.feet);
        let under = v.grid.kind(BlockPos::new(c.0, c.1 - 1, c.2));
        if matches!(under, Kind::Hazard | Kind::Water) || body.feet.y < v.feet.y - 0.5 || (body.on_ground && !standable(v.grid, c)) {
            return None;
        }
        if v.mobs.iter().any(|mob| mob.pos.horiz_dist(body.feet) < 0.8 && (mob.pos.y - body.feet.y).abs() < 1.5) {
            return None;
        }
        track.push(body.feet);
    }
    Some(track)
}

fn threats(v: &View) -> Vec<Threat> {
    let mut out: Vec<Threat> = v.projectiles.iter().map(|p| Threat::Flying(flight(p))).collect();
    for a in archers_on(v, v.feet).iter().filter(|a| a.drawing && a.draw_ticks <= BOW_DRAW_TICKS && a.pos.dist(v.feet) < BOW_RANGE) {
        out.push(Threat::Drawing { from: a.pos, loosed_at: (BOW_DRAW_TICKS - a.draw_ticks).max(1) as usize });
    }
    out
}

/// Trigger: standing still would pass an arrow closer than this.
const TRIGGER: f64 = 0.6;

/// The move for this tick, when an arrow would hit (or pass too close) if the bot stayed. With a
/// shield and `dodge_first` the dodge is taken only when it clears with margin (else the shield
/// decides); without a shield the best move is taken whenever it beats standing still.
pub fn step(v: &View, mem: &mut Memory, toward: Option<Vec3>) -> Option<Step> {
    let ths = threats(v);
    // behind a shield only a lone arrow is walked out of; crowds and fireballs are blocked
    let shielded_crowd = v.me.shield && (ths.len() > 1 || v.projectiles.iter().any(|p| p.kind != super::projectile::Kind::Arrow));
    if ths.is_empty() || shielded_crowd {
        mem.dodge = None;
        return None;
    }
    let base = clearance(&ths, &run(v, Move { dir: None, jump: None }).unwrap_or_else(|| vec![v.feet; WINDOW]));
    if base >= TRIGGER {
        mem.dodge = None;
        return None;
    }
    let prev = mem.dodge.map(|o| match o.jump {
        Some(0) => Move { dir: o.dir, jump: None },
        Some(j) => Move { dir: o.dir, jump: Some(j - 1) },
        None => o,
    });
    let mut best: Option<(f64, f64, Move)> = None;
    let dirs = (0..DIRS).map(Some).chain(std::iter::once(None));
    for dir in dirs {
        for jump in JUMPS {
            let m = Move { dir, jump };
            let Some(track) = run(v, m) else { continue };
            let clr = clearance(&ths, &track);
            let end = track[WINDOW - 1];
            let gain = toward.map_or(0.0, |t| v.feet.horiz_dist(t) - end.horiz_dist(t));
            let score = clr.min(1.0) * 10.0 + gain * 0.2 + if prev == Some(m) { 0.5 } else { 0.0 } - if jump.is_some() { 0.3 } else { 0.0 };
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, clr, m));
            }
        }
    }
    let (_, clr, m) = best?;
    let clears = clr >= MARGIN;
    let wanted = if v.me.shield && mem.dodge_first.0 { clears } else if v.me.shield { false } else { clr > base };
    if !wanted {
        mem.dodge = None;
        return None;
    }
    mem.dodge = Some(m);
    let walk = m.dir.map_or((0.0, 0.0), |d| (unit(d).0 * SPRINT_STEP, unit(d).1 * SPRINT_STEP));
    Some(Step { walk, jump: m.jump == Some(0), clearance: clr })
}
