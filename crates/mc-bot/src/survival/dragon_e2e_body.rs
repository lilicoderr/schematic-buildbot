//! The body of the end-to-end test: a [`Mock`] per dimension behind one inventory.

use super::dragon_e2e::{end_world, nether_world, overworld};
use crate::nav::Cell;
use crate::survival::end::sim_end::Sim;
use crate::survival::nether::dimension::Dim;
use crate::survival::plan::Inventory;
use crate::survival::run::body::{Animal, BlazeSeen, CampMove, CraftJob, Res, SmeltJob};
use crate::survival::run::endermen::Ender;
use crate::survival::run::mock::{Mock, MockAnimal};
use crate::survival::run::Body;
use crate::world::BlockPos;
use std::collections::{HashMap, HashSet};

/// What a dimension keeps while the bot is elsewhere.
pub struct Saved {
    pub terrain: fn(BlockPos) -> &'static str,
    pub changed: HashMap<BlockPos, &'static str>,
    pub feet: Cell,
    pub animals: Vec<MockAnimal>,
    pub spiders: Vec<(i32, Cell)>,
    pub blazes: Vec<(i32, f32)>,
}

pub struct E2e {
    pub m: Mock,
    pub dim: Dim,
    pub saved: HashMap<Dim, Saved>,
    pub mine: HashSet<BlockPos>,
    pub sneaking: bool,
    /// Endermen about in the Nether: (id, position, angry); kills so far.
    pub enders: Vec<Ender>,
    pub kills: u32,
    pub spawned: i32,
    pub sim: Sim,
    /// Every portal trip: (from, to, arrival cell).
    pub trips: Vec<(Dim, Dim, Cell)>,
    pub strong: super::dragon_e2e_far::StrongState,
    /// Deaths still to inflict in the End once the fight is under way (test hook).
    pub die_in_end: u32,
}

impl E2e {
    pub fn new(m: Mock) -> E2e {
        let mut saved = HashMap::new();
        saved.insert(Dim::Nether, Saved { terrain: nether_world, changed: HashMap::new(), feet: (0, 64, 0), animals: Vec::new(), spiders: Vec::new(), blazes: (1..=4).map(|i| (i, 20.0)).collect() });
        E2e { m, dim: Dim::Overworld, saved, mine: HashSet::new(), sneaking: false, enders: vec![Ender { id: 1, pos: (24.0, 64.0, 40.0), angry: false }, Ender { id: 2, pos: (30.0, 64.0, 50.0), angry: false }], kills: 0, spawned: 0, sim: Sim::new(), trips: Vec::new(), strong: Default::default(), die_in_end: 0 }
    }

    /// Leave the current dimension for `to`, standing at `at` there.
    pub fn switch(&mut self, to: Dim, at: Cell) {
        let from = self.dim;
        let mut s = self.saved.remove(&to).unwrap_or(Saved { terrain: if to == Dim::End { end_world } else { overworld }, changed: HashMap::new(), feet: at, animals: Vec::new(), spiders: Vec::new(), blazes: Vec::new() });
        std::mem::swap(&mut self.m.terrain, &mut s.terrain);
        std::mem::swap(&mut self.m.changed, &mut s.changed);
        std::mem::swap(&mut self.m.animals, &mut s.animals);
        std::mem::swap(&mut self.m.spiders, &mut s.spiders);
        std::mem::swap(&mut self.m.blazes, &mut s.blazes);
        s.feet = self.m.feet;
        self.saved.insert(from, s);
        self.m.feet = at;
        self.dim = to;
        self.trips.push((from, to, at));
    }

    /// Armor points of the best piece in every slot carried.
    pub fn armor_worn(&self) -> u32 {
        let mut best = [0u32; 4];
        let names = self.m.inv.items.keys().cloned().chain(self.m.inv.tools.iter().map(|t| t.0.clone()));
        for n in names {
            if let Some((slot, pts)) = crate::survival::combat::gear::armor_piece(&n) {
                best[slot - 5] = best[slot - 5].max(pts);
            }
        }
        best.iter().sum::<u32>().max(self.m.armor)
    }
}

macro_rules! lend {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {
        $(fn $name(&mut self, $($arg: $ty),*) -> $ret { self.m.$name($($arg),*) })*
    };
}

impl Body for E2e {
    fn feet(&self) -> Cell { self.m.feet() }
    fn block(&self, p: BlockPos) -> Option<&'static str> { self.m.block(p) }
    fn carried(&self) -> Inventory { self.m.carried() }
    fn worn_armor(&self) -> Vec<&'static str> { self.m.worn_armor() }
    fn free_slots(&self) -> usize { self.m.free_slots() }
    fn food(&self) -> i32 { self.m.food() }
    fn can_reach(&self, p: BlockPos) -> bool { self.m.can_reach(p) }
    fn health(&self) -> f32 { self.m.health() }
    fn armor_points(&self) -> u32 { self.armor_worn() }
    fn has_shield(&self) -> bool { self.m.has_shield() }
    fn has_bow(&self) -> bool { self.m.has_bow() }
    fn threat(&self) -> crate::survival::run::arbiter::Threat { self.m.threat() }
    fn creepers(&self) -> Vec<Cell> { self.m.creepers() }
    fn animals(&self, radius: f64) -> Vec<Animal> { self.m.animals(radius) }
    fn hostiles_near(&self, at: Cell, radius: f64) -> u32 { self.m.hostiles_near(at, radius) }
    fn is_night(&self) -> bool { self.m.is_night() }
    fn day_time(&self) -> Option<i64> { self.m.day_time() }
    fn blazes(&self) -> Vec<BlazeSeen> { self.m.blazes() }
    fn crop_age(&self, p: BlockPos) -> Option<u8> { self.m.crop_age(p) }
    fn dimension(&self) -> Option<Dim> { Some(self.dim) }
    fn endermen(&self) -> Vec<Ender> { if self.dim == Dim::Nether { self.enders.clone() } else { Vec::new() } }
    lend! {
        step(to: Cell) -> Res<()>; swim_up() -> Res<()>; dig(p: BlockPos) -> Res<()>;
        bridge(item: &str, floor: BlockPos) -> Res<()>; pillar(item: &str) -> Res<()>;
        place_nearby(item: &str) -> Res<BlockPos>; collect(items: &[&str], radius: f64) -> Res<()>;
        craft(job: &CraftJob, table: Option<BlockPos>) -> Res<()>; smelt(f: BlockPos, job: &SmeltJob) -> Res<()>;
        deposit(chest: BlockPos, items: &[(String, u32)]) -> Res<Vec<(String, u32)>>;
        withdraw(chest: BlockPos, item: &str, count: u32) -> Res<u32>; eat() -> Res<()>; toss(item: &str, count: u32) -> Res<u32>;
        attack(id: i32) -> Res<()>; feed(id: i32, item: &str) -> Res<()>; use_on(item: &str, p: BlockPos) -> Res<()>;
        wall_off(toward: Cell) -> Res<()>; place_at(item: &str, p: BlockPos) -> Res<()>; camp_move(m: CampMove) -> Res<()>;
        place_jump_at(item: &str, p: BlockPos) -> Res<()>;
    }
    fn rest(&mut self, millis: u64) -> Res<()> {
        // the spawner keeps making blazes
        if self.dim == Dim::Nether && self.m.blazes.len() < 3 {
            self.spawned += 1;
            self.m.blazes.push((100 + self.spawned, 20.0));
        }
        self.m.rest(millis)
    }
    fn respawn(&mut self) -> Res<()> {
        if self.dim != Dim::Overworld {
            self.switch(Dim::Overworld, (0, 64, 0));
        }
        // the death took the bow; its string comes back from the spiders of the night (see `Mock`)
        self.m.respawn()
    }
    fn wear_best(&mut self) -> Res<()> { Ok(()) }
    fn look_at_point(&mut self, p: (f64, f64, f64)) -> Res<()> {
        // staring at an enderman's head angers it
        for e in &mut self.enders {
            if (e.pos.0 - p.0).abs() < 1.0 && (e.pos.2 - p.2).abs() < 1.0 {
                e.angry = true;
            }
        }
        Ok(())
    }
    fn fight_around(&mut self, _millis: u64) -> Res<bool> {
        let Some(i) = self.enders.iter().position(|e| e.angry) else { return Ok(false) };
        let dead = self.enders.remove(i);
        self.kills += 1;
        self.m.drops.push((BlockPos::new(self.m.feet.0, self.m.feet.1, self.m.feet.2), "ender_pearl"));
        let at = (dead.pos.0 + 6.0, dead.pos.1, dead.pos.2 + 6.0);
        self.enders.push(Ender { id: dead.id + 100, pos: at, angry: false });
        Ok(true)
    }
    fn use_portal(&mut self) -> Res<()> { self.portal_trip() }
    fn nether(&mut self) -> Option<&mut dyn crate::survival::nether::body::NetherBody> { Some(self) }
    fn strong(&mut self) -> Option<&mut dyn crate::survival::stronghold::body::StrongBody> { Some(self) }
    fn end_body(&mut self) -> Option<&mut dyn crate::survival::end::driver::EndBody> {
        (self.dim == Dim::End).then_some(self)
    }
}
