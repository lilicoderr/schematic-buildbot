//! A body under watch: before every step of a walk, and before building, digging or pouring
//! lava, the host looks after the bot (mobs, health, fire, lava). Walks are re-checked step
//! by step, and digging stays where the user allowed it. Retreating is never held up.

use super::body::NetherBody;
use super::hazard::{pos, safe_stand};
use super::world::View;
use crate::nav::Cell;
use crate::survival::act::error::{fail, Result};
use crate::survival::run::protect::Rules;
use crate::world::{BlockPos, Face, Vec3};

/// At this health (of 20) or below the job stops.
pub const LOW_HEALTH: f32 = 12.0;

/// Why a bot in `cell` must stop what it is doing; `before` is its health at the last look.
pub fn danger(v: &dyn View, cell: Cell, health: f32, before: f32) -> Option<&'static str> {
    let burns = |p| matches!(v.block(p), Some("lava" | "fire" | "soul_fire"));
    let feet = pos(cell);
    let body = [feet, feet.offset(Face::Up)];
    if body.into_iter().any(burns) {
        Some("the bot is in fire or lava")
    } else if body.into_iter().any(|p| Face::HORIZONTAL.iter().any(|&s| v.block(p.offset(s)) == Some("lava"))) {
        Some("lava right beside the bot")
    } else if health < before {
        Some("the bot is taking damage")
    } else {
        (health <= LOW_HEALTH).then_some("health is low")
    }
}

/// What carries a watched body.
pub trait Host {
    type Body: NetherBody;
    fn body(&self) -> &Self::Body;
    fn body_mut(&mut self) -> &mut Self::Body;
    /// Fight or flee if need be; an error stops the job.
    fn watch(&mut self) -> Result<()>;
}

pub struct Watched<H: Host> {
    pub host: H,
    /// Where digging is allowed; the bot's own blocks may always be taken back.
    pub rules: Rules,
}

impl<H: Host> View for Watched<H> {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        self.host.body().block(p)
    }
    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        self.host.body().fluid_level(p)
    }
}

#[rustfmt::skip]
impl<H: Host> NetherBody for Watched<H> {
    fn cell(&self) -> Cell { self.host.body().cell() }
    fn count(&self, item: &str) -> i32 { self.host.body().count(item) }
    fn walk(&mut self, route: &[Cell]) -> Result<()> {
        for step in route.windows(2) {
            self.host.watch()?;
            if self.cell() != step[0] {
                return fail(format!("moved off the route at {:?}; stopping", self.cell()));
            }
            if !safe_stand(self, step[1]) {
                return fail(format!("{:?} is no longer safe to walk to", step[1]));
            }
            self.host.body_mut().walk(step)?;
        }
        Ok(())
    }
    fn escape(&mut self, route: &[Cell]) -> Result<()> { self.host.body_mut().walk(route) }
    fn sneak(&mut self, on: bool) -> Result<()> { self.host.body_mut().sneak(on) }
    fn creep_to(&mut self, point: Vec3) -> Result<()> {
        self.host.watch()?;
        self.host.body_mut().creep_to(point)
    }
    fn place(&mut self, item: &str, at: BlockPos) -> Result<()> {
        self.place_allowed(at)?;
        self.host.body_mut().place(item, at)
    }
    fn place_against(&mut self, item: &str, support: BlockPos, face: Face) -> Result<()> {
        self.place_allowed(support.offset(face))?;
        self.host.watch()?;
        self.host.body_mut().place_against(item, support, face)
    }
    fn dig(&mut self, at: BlockPos) -> Result<()> {
        if self.rules.protected(at) || (!self.placed_by_me(at) && !self.rules.may_dig_in(at)) {
            return fail(format!("digging {at:?} is not allowed there"));
        }
        self.host.watch()?;
        self.host.body_mut().dig(at)
    }
    fn use_on(&mut self, item: &str, block: BlockPos, face: Face, aim: Vec3) -> Result<()> { self.host.body_mut().use_on(item, block, face, aim) }
    fn use_bucket(&mut self, item: &str, aim: Vec3) -> Result<()> {
        if item == "lava_bucket" {
            self.host.watch()?;
        }
        self.host.body_mut().use_bucket(item, aim)
    }
    fn wait_block(&mut self, at: BlockPos, done: &dyn Fn(&str) -> bool, ticks: u32) -> Result<bool> { self.host.body_mut().wait_block(at, done, ticks) }
    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos> { self.host.body().find(names, limit) }
    fn is_protected(&self, at: BlockPos) -> bool { !self.rules.may_dig_in(at) || self.host.body().is_protected(at) }
    fn placed_by_me(&self, at: BlockPos) -> bool { self.host.body().placed_by_me(at) }
    fn natural_name(&self, at: BlockPos) -> Option<&'static str> { self.host.body().natural_name(at) }
    fn drops(&self, item: &str) -> Vec<Vec3> { self.host.body().drops(item) }
}

impl<H: Host> Watched<H> {
    /// Nothing is placed in a protected area. (`place` is not watched first: it is also
    /// how loose lava gets covered.)
    fn place_allowed(&self, at: BlockPos) -> Result<()> {
        if self.rules.protected(at) {
            return fail(format!("{at:?} is protected"));
        }
        Ok(())
    }
}
