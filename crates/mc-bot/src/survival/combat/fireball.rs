//! Ghast fireballs met while travelling (no fight going on): a shield blocks them, without one
//! the bot sidesteps out of the line (dodge_move.rs). Pure; the caller executes the decision.

use super::dodge_move;
use super::projectile::{arrival_within, Kind};
use super::view::{Decision, Memory, View};
use crate::world::Vec3;

/// A ball arriving within this many ticks is answered.
const WITHIN: i32 = 24;
/// A fireball's blast reaches about this far from its line.
const REACH: f64 = 1.5;

pub fn fireball_reaction(v: &View, mem: &mut Memory) -> Option<Decision> {
    let ball = v
        .projectiles
        .iter()
        .filter(|p| p.kind == Kind::Fireball)
        .filter(|p| arrival_within(p, v.feet, REACH).is_some_and(|t| t <= WITHIN))
        .min_by_key(|p| arrival_within(p, v.feet, REACH).unwrap_or(i32::MAX))?;
    if v.me.shield {
        let face = Vec3::new(ball.pos.x, ball.pos.y, ball.pos.z);
        return Some(Decision::Block {
            face,
            path: Vec::new(),
        });
    }
    let step = dodge_move::step(v, mem, None)?;
    Some(Decision::Dodge {
        walk: step.walk,
        jump: step.jump,
        face: None,
    })
}
