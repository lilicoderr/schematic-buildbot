//! The End's entities as the server shows them (1.21.1 type ids from PrismarineJS minecraft-data
//! `pc/1.20.5/entities.json`, which 1.21.1 shares): the dragon with its phase and head, end
//! crystals, dragon fireballs, breath clouds and endermen. Fed by `combat::tracker::Tracker`.

use super::dragon::Phase;
use crate::data::entities as E;
use super::{Cloud, Crystal, DragonSeen};
use crate::survival::combat::projectile::{Kind, Projectile};
use crate::survival::combat::wire::DataValue;
use crate::world::Vec3;
use std::collections::HashMap;

pub const AREA_EFFECT_CLOUD: i32 = E::AREA_EFFECT_CLOUD;
pub const DRAGON_FIREBALL: i32 = E::DRAGON_FIREBALL;
pub const END_CRYSTAL: i32 = E::END_CRYSTAL;
pub const ENDER_DRAGON: i32 = E::ENDER_DRAGON;
pub const ENDERMAN: i32 = E::ENDERMAN;
/// EnderDragon.DATA_PHASE: an int after the mob's own data (living 8-14, mob 15).
pub const PHASE_INDEX: u8 = E::DATA_DRAGON_PHASE;
/// How far in front of the body the head part is (the dragon model's head offset).
pub const HEAD_REACH: f64 = 6.5;
/// The dragon's sub parts have the ids after its own, head first (EnderDragon.setId).
pub fn head_id(dragon: i32) -> i32 {
    dragon + 1
}

#[derive(Debug, Clone, Copy)]
struct Body {
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
}

#[derive(Default)]
pub struct EndWorld {
    dragon: Option<(i32, Body)>,
    /// The phase the server last sent (data index 16), which beats the motion heuristic.
    pub phase_id: Option<i32>,
    crystals: HashMap<i32, Vec3>,
    fireballs: HashMap<i32, Projectile>,
    clouds: HashMap<i32, Vec3>,
    enders: HashMap<i32, Vec3>,
    /// Crystals the server removed since the last drain (their ids).
    pub destroyed: Vec<i32>,
    /// The id the dragon was last added under (its death event comes from that id).
    last_dragon: Option<i32>,
    /// The dragon's death was seen (see [`EndWorld::event`]). Removal alone is not a death.
    dead: bool,
}

impl EndWorld {
    pub fn add(&mut self, id: i32, type_id: i32, pos: Vec3, yaw: f32, vel: Vec3) {
        match type_id {
            ENDER_DRAGON => {
                self.last_dragon = Some(id);
                self.dragon = Some((id, Body { pos, vel: Vec3::new(0.0, 0.0, 0.0), yaw }));
            }
            END_CRYSTAL => drop(self.crystals.insert(id, pos)),
            DRAGON_FIREBALL => drop(self.fireballs.insert(id, Projectile { id, kind: Kind::Fireball, pos, vel })),
            AREA_EFFECT_CLOUD => drop(self.clouds.insert(id, pos)),
            ENDERMAN => drop(self.enders.insert(id, pos)),
            _ => {}
        }
    }

    pub fn moved(&mut self, id: i32, to: impl Fn(Vec3) -> Vec3, yaw: Option<f32>) {
        if let Some((did, b)) = self.dragon.as_mut().filter(|d| d.0 == id) {
            let _ = did;
            let old = b.pos;
            b.pos = to(old);
            let step = Vec3::new(b.pos.x - old.x, b.pos.y - old.y, b.pos.z - old.z);
            b.vel = Vec3::new(b.vel.x * 0.5 + step.x * 0.5, b.vel.y * 0.5 + step.y * 0.5, b.vel.z * 0.5 + step.z * 0.5);
            if let Some(y) = yaw {
                b.yaw = y;
            }
        }
        for m in [&mut self.crystals, &mut self.clouds, &mut self.enders] {
            if let Some(p) = m.get_mut(&id) {
                *p = to(*p);
            }
        }
        if let Some(f) = self.fireballs.get_mut(&id) {
            f.pos = to(f.pos);
        }
    }

    pub fn motion(&mut self, id: i32, v: Vec3) {
        if let Some(f) = self.fireballs.get_mut(&id) {
            f.vel = v;
        }
    }

    pub fn remove(&mut self, id: i32) {
        if self.crystals.remove(&id).is_some() {
            self.destroyed.push(id);
        }
        if self.dragon.as_ref().is_some_and(|d| d.0 == id) {
            if !self.dead && std::env::var_os("SURVIVAL_DIAG").is_some() {
                eprintln!("diag dragon #{id} removed while alive (lost sight, not a death)");
            }
            self.dragon = None;
            self.phase_id = None;
        }
        self.fireballs.remove(&id);
        self.clouds.remove(&id);
        self.enders.remove(&id);
    }

    /// An entity event. Status 3 is a living entity's death: the dragon's death is seen this way.
    pub fn event(&mut self, id: i32, status: u8) {
        if status == 3 && self.last_dragon == Some(id) && !self.dead {
            self.dead = true;
            if std::env::var_os("SURVIVAL_DIAG").is_some() {
                eprintln!("diag dragon #{id}: death event");
            }
        }
    }

    pub fn data(&mut self, id: i32, values: &[(u8, DataValue)]) {
        if self.dragon.as_ref().is_some_and(|d| d.0 == id) {
            for &(i, v) in values {
                if let (PHASE_INDEX, DataValue::Int(p)) = (i, v) {
                    self.phase_id = Some(p);
                }
            }
        }
    }

    pub fn tick(&mut self) {
        for f in self.fireballs.values_mut() {
            f.pos = Vec3::new(f.pos.x + f.vel.x, f.pos.y + f.vel.y, f.pos.z + f.vel.z);
        }
        if let Some((_, b)) = self.dragon.as_mut() {
            b.pos = Vec3::new(b.pos.x + b.vel.x, b.pos.y + b.vel.y, b.pos.z + b.vel.z);
            b.vel = Vec3::new(b.vel.x * 0.9, b.vel.y * 0.9, b.vel.z * 0.9);
        }
    }

    pub fn dragon_id(&self) -> Option<i32> {
        self.dragon.as_ref().map(|d| d.0)
    }

    /// Crystals; `caged` is decided by the caller from the blocks around each one.
    pub fn crystals(&self, caged: impl Fn(Vec3) -> bool) -> Vec<Crystal> {
        let mut v: Vec<Crystal> = self.crystals.iter().map(|(&id, &pos)| Crystal { id, pos, caged: caged(pos) }).collect();
        v.sort_by_key(|c| c.id);
        v
    }

    pub fn dragon(&self) -> Option<DragonSeen> {
        let (_, b) = self.dragon.as_ref()?;
        let yaw = f64::from(b.yaw).to_radians();
        // the model's head is on the side the yaw turns away from
        let head = Vec3::new(b.pos.x + yaw.sin() * HEAD_REACH, b.pos.y + 1.0, b.pos.z - yaw.cos() * HEAD_REACH);
        Some(DragonSeen { pos: b.pos, vel: b.vel, head })
    }

    pub fn phase(&self) -> Option<Phase> {
        self.phase_id.map(Phase::from_server)
    }

    pub fn clouds(&self) -> Vec<Cloud> {
        self.clouds.values().map(|&pos| Cloud { pos, radius: 3.0 }).collect()
    }

    pub fn fireballs(&self) -> Vec<Projectile> {
        self.fireballs.values().copied().collect()
    }

    pub fn enders(&self) -> Vec<Vec3> {
        self.enders.values().copied().collect()
    }

    pub fn forget_all(&mut self) {
        *self = EndWorld::default();
    }
}

impl EndWorld {
    /// The dragon died: its death event was seen (the exit portal opens then). A dragon that is
    /// only gone from the tracked entities (out of range, chunk unloaded) is not dead.
    pub fn dragon_dead(&self) -> bool {
        self.dead
    }
}
