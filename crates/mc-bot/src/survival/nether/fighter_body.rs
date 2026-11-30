//! A [`Fighter`] as a nether body: everything is the hands', except that it can also bridge a
//! lava sea or a ravine (it has the mob tracker and the bridge driver the bare hands lack).

use super::body::NetherBody;
use super::world::View;
use crate::nav::{cell_feet, Cell};
use crate::survival::act::error::Result;
use crate::survival::combat::bowplay::type_id;
use crate::survival::combat::fighter::Fighter;
use crate::survival::moves::clutch::Dim;
use crate::world::{BlockPos, Face, Vec3};

/// A ghast this close counts as in sight.
const GHAST: i32 = 45;
const GHAST_RANGE: f64 = 64.0;

impl View for Fighter {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        View::block(&self.hands, p)
    }
    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        self.hands.fluid_level(p)
    }
}

impl NetherBody for Fighter {
    fn cell(&self) -> Cell {
        NetherBody::cell(&self.hands)
    }
    fn count(&self, item: &str) -> i32 {
        self.hands.count(item)
    }
    fn walk(&mut self, route: &[Cell]) -> Result<()> {
        self.hands.walk(route)
    }
    fn sneak(&mut self, on: bool) -> Result<()> {
        self.hands.sneak(on)
    }
    fn creep_to(&mut self, point: Vec3) -> Result<()> {
        self.hands.creep_to(point)
    }
    fn place(&mut self, item: &str, at: BlockPos) -> Result<()> {
        NetherBody::place(&mut self.hands, item, at)
    }
    fn place_against(&mut self, item: &str, support: BlockPos, face: Face) -> Result<()> {
        self.hands.place_against(item, support, face)
    }
    fn dig(&mut self, at: BlockPos) -> Result<()> {
        NetherBody::dig(&mut self.hands, at)
    }
    fn use_on(&mut self, item: &str, block: BlockPos, face: Face, aim: Vec3) -> Result<()> {
        self.hands.use_on(item, block, face, aim)
    }
    fn use_bucket(&mut self, item: &str, aim: Vec3) -> Result<()> {
        self.hands.use_bucket(item, aim)
    }
    fn wait_block(&mut self, at: BlockPos, done: &dyn Fn(&str) -> bool, ticks: u32) -> Result<bool> {
        self.hands.wait_block(at, done, ticks)
    }
    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos> {
        NetherBody::find(&self.hands, names, limit)
    }
    fn is_protected(&self, at: BlockPos) -> bool {
        self.hands.is_protected(at)
    }
    fn natural_name(&self, at: BlockPos) -> Option<&'static str> {
        self.hands.natural_name(at)
    }
    fn placed_by_me(&self, at: BlockPos) -> bool {
        self.hands.placed_by_me(at)
    }
    fn escape(&mut self, route: &[Cell]) -> Result<()> {
        self.hands.escape(route)
    }
    fn drops(&self, item: &str) -> Vec<Vec3> {
        self.hands.drops(item)
    }

    fn cross_gap(&mut self, goal: Cell) -> Result<bool> {
        self.sense();
        let feet = self.body.feet;
        let shield = self.tracker.mobs().iter().any(|m| type_id(m) == GHAST && feet.dist(m.pos) < GHAST_RANGE);
        let goal = cell_feet(goal);
        match crate::survival::moves::live::cross_gap(self, goal, false, shield, Dim::Nether) {
            Ok(r) => Ok(r.placed > 0 || r.done),
            // no plan (no far side in line, too few blocks): the journey reports its dead end
            Err(e) if e.to_string().contains("far side") || e.to_string().contains("blocks") || e.to_string().contains("ground path") => Ok(false),
            Err(e) => Err(e),
        }
    }
}
