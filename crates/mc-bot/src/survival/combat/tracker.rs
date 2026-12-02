//! Entities from the server's packets: the four mobs, everything else that lives (bystanders,
//! never harmed) and the pushes the server gives the bot.

use super::mobdata;
use crate::data::entities as E;
use super::mobs::{Hostile, MobKind, ARROW_TYPE};
use super::projectile::{Kind, Projectile};
use super::wire::{self, DataValue};
use crate::world::Vec3;
use mc_proto::buf::PacketBuf;
use std::collections::HashMap;

/// Ticks an arrow may still be flying after the skeleton lowered its bow.
const ARROW_FLIGHT: i32 = 14;
/// Entity types that are not alive: item, experience orb, arrow, area effect cloud.
const LIFELESS: [i32; 10] = [E::ITEM, E::EVOKER_FANGS, ARROW_TYPE, E::ARMOR_STAND, E::AREA_EFFECT_CLOUD, E::DRAGON_FIREBALL, E::END_CRYSTAL, E::ENDER_DRAGON, FIREBALL_TYPE, E::SMALL_FIREBALL];
/// The ghast's fireball (registry name `fireball`, 62; 41 is the firework rocket).
pub const FIREBALL_TYPE: i32 = E::FIREBALL;
/// A fireball is followed this long (it flies far and never slows).
const FIREBALL_LIFE: i32 = 120;
/// Ticks an arrow is followed after it appeared (a 15 block shot flies about 10): one that was
/// stuck in a block is not extrapolated forever.
const ARROW_LIFE: i32 = 40;

#[derive(Default)]
pub struct Tracker {
    mobs: HashMap<i32, Hostile>,
    others: HashMap<i32, Vec3>,
    loosed: HashMap<i32, i32>,
    /// Arrows in flight and the ticks they have been followed.
    arrows: HashMap<i32, (Projectile, i32)>,
    /// A velocity (blocks per tick) the server just gave the bot.
    pub push: Option<Vec3>,
    /// Added velocity from explosions.
    pub blast_push: Option<Vec3>,
    pub died: bool,
    /// The bot's own entity data says it is on fire (index 0 bit 0).
    pub burning: bool,
    pub shield_disabled: bool,
    /// Ids of mobs the server reported dead.
    pub killed: Vec<i32>,
    /// Hits the bot's shield stopped (entity event 29 on the bot).
    pub blocked: u32,
    /// Hurt events on a mob the bot tracks (entity event 2): hits that landed on a mob.
    pub hurt_mobs: u32,
    /// The End's entities (survival::end::world).
    pub end: crate::survival::end::world::EndWorld,
}

impl Tracker {
    pub fn mobs(&self) -> Vec<Hostile> {
        let mut out: Vec<Hostile> = self.mobs.values().cloned().collect();
        out.sort_by_key(Hostile::id);
        out
    }
    pub fn mob(&self, id: i32) -> Option<&Hostile> {
        self.mobs.get(&id)
    }
    /// The arrows flying about, extrapolated with the flight model between the server's updates.
    pub fn projectiles(&self) -> Vec<Projectile> {
        self.arrows.values().map(|a| a.0).collect()
    }
    pub fn bystanders(&self) -> Vec<Vec3> {
        self.others.values().copied().collect()
    }
    pub fn forget_all(&mut self) {
        *self = Tracker::default();
    }

    fn moved(&mut self, id: i32, to: impl Fn(Vec3) -> Vec3) {
        if let Some(m) = self.mobs.get_mut(&id) {
            let old = m.pos;
            m.pos = to(old);
            if m.pos.dist(old) > 20.0 && std::env::var_os("SURVIVAL_DIAG").is_some() {
                eprintln!("diag jump {:?} #{id} {old:?} -> {:?}", m.kind(), m.pos);
            }
            // mobs report every few ticks: spread the step over them for a blocks per tick estimate
            let step = Vec3::new((m.pos.x - old.x) / 3.0, (m.pos.y - old.y) / 3.0, (m.pos.z - old.z) / 3.0);
            m.vel = Vec3::new(m.vel.x * 0.5 + step.x * 0.5, m.vel.y * 0.5 + step.y * 0.5, m.vel.z * 0.5 + step.z * 0.5);
        } else if let Some(p) = self.others.get_mut(&id) {
            *p = to(*p);
        } else if let Some(a) = self.arrows.get_mut(&id) {
            a.0.pos = to(a.0.pos);
        }
    }

    /// Apply one clientbound packet; `own` is the bot's entity id.
    pub fn on_packet(&mut self, own: i32, id: i32, b: &mut PacketBuf) -> Option<()> {
        match id {
            wire::CB_ADD_ENTITY => {
                let Some((eid, type_id, pos)) = wire::add_entity(b) else {
                    if std::env::var_os("SURVIVAL_DIAG").is_some() {
                        eprintln!("diag add_entity parse failed");
                    }
                    return None;
                };
                if (type_id == 8 || pos.dist(Vec3::new(331.0, 56.0, 30.0)) < 20.0) && std::env::var_os("SURVIVAL_DIAG").is_some() {
                    eprintln!("diag add type {type_id} {eid} at {pos:?}");
                }
                // a reused id (a proxy switching servers, say) must never inherit what the old
                // entity was: a player must not become a target through a stale mob
                self.mobs.remove(&eid);
                self.others.remove(&eid);
                self.loosed.remove(&eid);
                self.arrows.remove(&eid);
                self.end.remove(eid);
                if matches!(type_id, E::AREA_EFFECT_CLOUD | E::DRAGON_FIREBALL | E::END_CRYSTAL | E::ENDER_DRAGON | E::ENDERMAN) {
                    let (yaw, vel) = wire::trailing(b).unwrap_or((0.0, Vec3::new(0.0, 0.0, 0.0)));
                    self.end.add(eid, type_id, pos, yaw, vel);
                }
                if type_id == FIREBALL_TYPE || type_id == E::SMALL_FIREBALL {
                    let vel = wire::trailing_motion(b).unwrap_or(Vec3::new(0.0, 0.0, 0.0));
                    self.arrows.insert(eid, (Projectile { id: eid, kind: Kind::Fireball, pos, vel }, 0));
                }
                if type_id == ARROW_TYPE {
                    let vel = wire::trailing_motion(b).unwrap_or(Vec3::new(0.0, 0.0, 0.0));
                    self.arrows.insert(eid, (Projectile { id: eid, kind: Kind::Arrow, pos, vel }, 0));
                }
                match Hostile::new(eid, type_id, pos) {
                    Some(m) => drop(self.mobs.insert(eid, m)),
                    None if !LIFELESS.contains(&type_id) => drop(self.others.insert(eid, pos)),
                    None => {}
                }
            }
            wire::CB_MOVE_POS | wire::CB_MOVE_POS_ROT => {
                let (eid, d) = wire::move_delta(b)?;
                let yaw = (id == wire::CB_MOVE_POS_ROT).then(|| b.read_u8().ok()).flatten().map(|y| f32::from(y) * 360.0 / 256.0);
                self.end.moved(eid, |p| Vec3::new(p.x + d.x, p.y + d.y, p.z + d.z), yaw);
                self.moved(eid, |p| Vec3::new(p.x + d.x, p.y + d.y, p.z + d.z));
            }
            wire::CB_TELEPORT_ENTITY => {
                let eid = b.read_varint().ok()?;
                let to = wire::vec3(b)?;
                let yaw = b.read_u8().ok().map(|y| f32::from(y) * 360.0 / 256.0);
                self.end.moved(eid, |_| to, yaw);
                self.moved(eid, |_| to);
            }
            wire::CB_REMOVE_ENTITIES => {
                for eid in wire::id_list(b)? {
                    if self.mobs.get(&eid).is_some_and(|m| m.kind() == super::mobs::MobKind::Other(8)) && std::env::var_os("SURVIVAL_DIAG").is_some() {
                        eprintln!("diag remove blaze {eid}");
                    }
                    self.end.remove(eid);
                    self.mobs.remove(&eid);
                    self.others.remove(&eid);
                    self.arrows.remove(&eid);
                }
            }
            wire::CB_ENTITY_EVENT => {
                let (eid, event) = (b.read_i32().ok()?, b.read_u8().ok()?);
                if event == 3 && self.mobs.remove(&eid).is_some() {
                    self.killed.push(eid);
                }
                if event == 2 && eid != own && self.mobs.contains_key(&eid) {
                    self.hurt_mobs += 1;
                }
                if event == 29 && eid == own {
                    self.blocked += 1;
                }
                self.end.event(eid, event);
                self.shield_disabled |= eid == own && event == 30;
            }
            wire::CB_SET_ENTITY_DATA => {
                let eid = b.read_varint().ok()?;
                let values = wire::entity_data(b);
                self.end.data(eid, &values);
                if eid == own {
                    for &(i, v) in &values {
                        if let (0, DataValue::Byte(f)) = (i, v) {
                            self.burning = f & 1 != 0;
                        }
                    }
                }
                self.data(eid, &values);
            }
            wire::CB_SET_ENTITY_MOTION => {
                let (eid, v) = wire::motion(b)?;
                self.end.motion(eid, v);
                if eid == own {
                    self.push = Some(v);
                }
                if let Some(a) = self.arrows.get_mut(&eid) {
                    a.0.vel = v;
                }
            }
            wire::CB_EXPLODE => {
                let v = wire::explosion_push(b)?;
                let sum = self.blast_push.map_or(v, |p| Vec3::new(p.x + v.x, p.y + v.y, p.z + v.z));
                self.blast_push = Some(sum);
            }
            wire::CB_COMBAT_KILL => self.died |= b.read_varint().ok()? == own,
            _ => {}
        }
        Some(())
    }

    fn data(&mut self, eid: i32, values: &[(u8, DataValue)]) {
        let Some(m) = self.mobs.get_mut(&eid) else { return };
        for &(index, value) in values {
            match (index, value) {
                // blaze: bit 0 of its flags is set while it charges and looses fireballs
                (E::DATA_BLAZE_FLAGS, DataValue::Byte(f)) if m.kind() == MobKind::Other(E::BLAZE) => {
                    if std::env::var_os("SURVIVAL_DIAG").is_some() {
                        eprintln!("diag blaze-meta #{eid} idx16 byte {f:#04x}");
                    }
                    m.drawing = f & 1 != 0
                }
                (E::DATA_HAND_STATES, DataValue::Byte(f)) if m.kind() == MobKind::Skeleton => {
                    let drawing = f & 1 != 0;
                    if !drawing && m.drawing && m.draw_ticks >= 15 {
                        self.loosed.insert(eid, ARROW_FLIGHT);
                    }
                    if drawing {
                        self.loosed.remove(&eid);
                        m.draw_ticks = if m.drawing { m.draw_ticks } else { 0 };
                    }
                    m.drawing = drawing || self.loosed.contains_key(&eid);
                }
                (E::DATA_HEALTH, DataValue::Float(h)) => m.health = h,
                // slime and magma cube: size 1, 2 or 4 (index 16, after the mob flags)
                (E::DATA_SLIME_SIZE, DataValue::Int(s)) if matches!(m.kind(), MobKind::Other(E::SLIME | E::MAGMA_CUBE)) => {
                    m.size = s.clamp(1, 127);
                    m.health = mobdata::slime_health(m.size);
                }
                // enderman: index 17 is "creepy", the open-mouthed screaming of an angry one
                (E::DATA_ENDERMAN_SCREAMING, DataValue::Bool(angry)) if m.kind() == MobKind::Other(E::ENDERMAN) => m.aggressive = angry,
                (E::DATA_MOB_FLAGS, DataValue::Byte(_)) if m.kind() == MobKind::Other(E::ENDERMAN) => {}
                (E::DATA_MOB_FLAGS, DataValue::Byte(f)) => m.aggressive = f & E::MOB_FLAG_AGGRESSIVE != 0,
                (E::DATA_CREEPER_STATE, DataValue::Int(dir)) if m.kind() == MobKind::Creeper => m.swelling = dir > 0,
                (E::DATA_ZOMBIE_BABY, DataValue::Bool(baby)) if m.kind() == MobKind::Zombie => m.baby = baby,
                (E::DATA_PIGLIN_BABY, DataValue::Bool(baby)) if m.kind() == MobKind::Other(E::PIGLIN) => m.baby = baby,
                _ => {}
            }
        }
    }

    /// Advance the fuse and bow timers by one client tick.
    pub fn tick(&mut self) {
        self.end.tick();
        for m in self.mobs.values_mut() {
            m.vel = Vec3::new(m.vel.x * 0.97, m.vel.y * 0.97, m.vel.z * 0.97);
            m.swell_ticks = if m.swelling { (m.swell_ticks + 1).min(30) } else { (m.swell_ticks - 1).max(0) };
            if m.drawing {
                m.draw_ticks += 1;
            }
        }
        self.arrows.retain(|_, a| {
            a.1 += 1;
            a.0.pos = Vec3::new(a.0.pos.x + a.0.vel.x, a.0.pos.y + a.0.vel.y, a.0.pos.z + a.0.vel.z);
            if a.0.kind == Kind::Fireball {
                return a.1 < FIREBALL_LIFE;
            }
            a.0.vel = Vec3::new(a.0.vel.x * 0.99, a.0.vel.y * 0.99 - 0.05, a.0.vel.z * 0.99);
            a.1 < ARROW_LIFE
        });
        let mobs = &mut self.mobs;
        self.loosed.retain(|eid, left| {
            *left -= 1;
            if *left <= 0 {
                if let Some(m) = mobs.get_mut(eid) {
                    m.drawing = false;
                }
            }
            *left > 0
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blaze_charges_and_the_bot_burns_by_entity_flags() {
        let mut t = Tracker::default();
        let mut b = PacketBuf::new();
        b.write_varint(7);
        b.write_uuid(1);
        b.write_varint(8);
        for v in [1.0, 64.0, 2.0] {
            b.write_f64(v);
        }
        t.on_packet(1, wire::CB_ADD_ENTITY, &mut b).unwrap();
        t.data(7, &[(16, DataValue::Byte(1))]);
        assert!(t.mob(7).unwrap().drawing);
        t.data(7, &[(16, DataValue::Byte(0))]);
        assert!(!t.mob(7).unwrap().drawing);
    }

    fn add(t: &mut Tracker, eid: i32, type_id: i32) {
        let mut b = PacketBuf::new();
        b.write_varint(eid);
        b.write_uuid(1);
        b.write_varint(type_id);
        for v in [1.0, 64.0, 2.0] {
            b.write_f64(v);
        }
        t.on_packet(1, wire::CB_ADD_ENTITY, &mut b).unwrap();
    }

    #[test]
    fn a_dragon_removed_while_alive_is_not_dead_its_death_event_is() {
        // the server also removes entities out of tracking range: that is not a death
        let mut t = Tracker::default();
        add(&mut t, 10, E::ENDER_DRAGON);
        let mut rm = PacketBuf::new();
        rm.write_varint(1);
        rm.write_varint(10);
        t.on_packet(1, wire::CB_REMOVE_ENTITIES, &mut rm).unwrap();
        assert!(t.end.dragon().is_none(), "the dragon is out of sight");
        assert!(!t.end.dragon_dead(), "a removal while healthy must not end the fight");
        let mut ev = PacketBuf::new();
        ev.write_i32(10);
        ev.write_u8(3);
        t.on_packet(1, wire::CB_ENTITY_EVENT, &mut ev).unwrap();
        assert!(t.end.dragon_dead(), "the death event ends the fight");
    }

    #[test]
    fn a_ghast_fireball_is_tracked_and_flies_straight() {
        let mut t = Tracker::default();
        let mut b = PacketBuf::new();
        b.write_varint(5);
        b.write_uuid(1);
        b.write_varint(FIREBALL_TYPE);
        for v in [0.0, 64.0, 30.0] {
            b.write_f64(v);
        }
        b.write_u8(0);
        b.write_u8(0);
        b.write_u8(0);
        b.write_varint(0);
        for v in [0i16, 0, -8000] {
            b.write_i16(v);
        }
        t.on_packet(1, wire::CB_ADD_ENTITY, &mut b).unwrap();
        assert!(t.mobs().is_empty() && t.bystanders().is_empty());
        for _ in 0..10 {
            t.tick();
        }
        let p = t.projectiles();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, Kind::Fireball);
        assert!((p[0].pos.z - 20.0).abs() < 1e-6 && (p[0].vel.z + 1.0).abs() < 1e-6, "{:?}", p[0]);
    }

    #[test]
    fn a_blaze_volley_of_small_fireballs_is_tracked_and_covered() {
        let mut t = Tracker::default();
        for (n, z) in [(5, 30.0), (6, 36.0), (7, 42.0)] {
            let mut b = PacketBuf::new();
            b.write_varint(n);
            b.write_uuid(1);
            b.write_varint(E::SMALL_FIREBALL);
            for v in [0.5, 65.0, z] {
                b.write_f64(v);
            }
            b.write_u8(0);
            b.write_u8(0);
            b.write_u8(0);
            b.write_varint(0);
            for v in [0i16, 0, -8000] {
                b.write_i16(v);
            }
            t.on_packet(1, wire::CB_ADD_ENTITY, &mut b).unwrap();
        }
        assert!(t.mobs().is_empty() && t.bystanders().is_empty());
        let p = t.projectiles();
        assert_eq!(p.len(), 3);
        assert!(p.iter().all(|q| q.kind == Kind::Fireball));
        // balls 6 ticks (6 blocks) apart land 6 ticks apart, so the shield turns for each in order
        let plan = super::super::projectile::cover_plan(&p, Vec3::new(0.5, 64.0, 0.5));
        assert_eq!(plan.len(), 3);
        assert!(plan.windows(2).all(|w| w[1].arrives - w[0].arrives == 6), "{plan:?}");
    }

    #[test]
    fn a_player_reusing_a_mob_id_is_not_a_target() {
        use crate::survival::combat::mobs::PLAYER_TYPE;
        let mut t = Tracker::default();
        add(&mut t, 9, 124);
        add(&mut t, 9, PLAYER_TYPE);
        assert!(t.mob(9).is_none() && t.mobs().is_empty());
        assert_eq!(t.bystanders().len(), 1);
        // and back: the player's old position must not linger as a bystander
        add(&mut t, 9, 23);
        assert!(t.mob(9).is_some() && t.bystanders().is_empty());
        add(&mut t, 9, ARROW_TYPE);
        assert!(t.mob(9).is_none() && t.bystanders().is_empty());
    }

    fn data(t: &mut Tracker, eid: i32, entries: &[(u8, u8, i32)]) {
        let mut b = PacketBuf::new();
        b.write_varint(eid);
        for &(index, serializer, value) in entries {
            b.write_u8(index);
            b.write_varint(i32::from(serializer));
            match serializer {
                8 => b.write_bool(value != 0),
                _ => b.write_varint(value),
            }
        }
        b.write_u8(0xff);
        t.on_packet(1, wire::CB_SET_ENTITY_DATA, &mut b).unwrap();
    }

    #[test]
    fn piglin_baby_flag_is_index_17_not_the_zombification_immunity_at_16() {
        let mut t = Tracker::default();
        add(&mut t, 5, 78);
        data(&mut t, 5, &[(16, 8, 1)]);
        assert!(!t.mob(5).unwrap().baby);
        data(&mut t, 5, &[(17, 8, 1)]);
        assert!(t.mob(5).unwrap().baby);
    }

    #[test]
    fn slime_size_and_enderman_anger_come_from_entity_data() {
        let mut t = Tracker::default();
        add(&mut t, 3, 93);
        add(&mut t, 4, 33);
        assert!(!t.mob(4).unwrap().aggressive);
        data(&mut t, 3, &[(16, 1, 4)]);
        data(&mut t, 4, &[(17, 8, 1)]);
        let s = t.mob(3).unwrap();
        assert_eq!(s.size, 4);
        assert!(s.health > 1.0 && s.height() > 2.0);
        assert!(t.mob(4).unwrap().aggressive);
        data(&mut t, 4, &[(17, 8, 0)]);
        assert!(!t.mob(4).unwrap().aggressive);
    }

    #[test]
    fn a_mounted_player_is_guarded_by_the_vehicle() {
        // the server moves only the vehicle of a rider: the vehicle must count as a bystander
        use crate::survival::combat::gear::sweep_safe;
        let mut t = Tracker::default();
        add(&mut t, 5, crate::survival::combat::mobs::PLAYER_TYPE);
        add(&mut t, 8, 9);
        let mut away = PacketBuf::new();
        away.write_varint(8);
        for v in [20.0, 64.0, 2.0] {
            away.write_f64(v);
        }
        t.on_packet(1, wire::CB_TELEPORT_ENTITY, &mut away).unwrap();
        assert!(!sweep_safe(Vec3::new(21.0, 64.0, 2.0), &t.bystanders()));
    }

    #[test]
    fn players_are_bystanders_and_only_mobs_can_be_targets() {
        let mut t = Tracker::default();
        add(&mut t, 5, crate::survival::combat::mobs::PLAYER_TYPE);
        add(&mut t, 6, 23);
        add(&mut t, 7, ARROW_TYPE);
        assert!(t.mob(5).is_none() && t.mob(6).is_some());
        assert_eq!(t.bystanders().len(), 1);
        add(&mut t, 9, 124);
        add(&mut t, 9, crate::survival::combat::mobs::PLAYER_TYPE);
        assert!(t.mob(9).is_none(), "the id now belongs to a player");
        let mut data = PacketBuf::new();
        data.write_varint(6);
        data.write_u8(16);
        data.write_varint(1);
        data.write_varint(1);
        data.write_u8(0xff);
        t.on_packet(1, wire::CB_SET_ENTITY_DATA, &mut data).unwrap();
        t.tick();
        assert!(t.mob(6).unwrap().swelling && t.mob(6).unwrap().swell_ticks == 1);
    }
}
