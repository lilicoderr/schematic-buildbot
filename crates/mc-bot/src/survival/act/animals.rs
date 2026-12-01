//! Animals around the bot, from the server's entity packets, and the few things done to them:
//! hit one, feed one. Only five species are ever tracked as animals (cow, pig, sheep, chicken,
//! rabbit), so a player, a villager, an iron golem or a pet can never be picked as prey; every
//! other entity is remembered by position alone, to keep a sword sweep off whatever stands next
//! to the target. Entity type ids are 1.21.1 (protocol 767); they are checked against the item
//! (58), arrow (4), creeper (23), skeleton (91), spider (100), zombie (124) and player (128)
//! ids the rest of the code already relies on, but not yet against a live server.

use super::error::{fail, Result};
use super::ids::*;
use super::place::cursor;
use super::session::Hands;
use crate::survival::combat::gear::{best_weapon, charge_ticks};
use crate::world::{BlockPos, Face, Vec3};
use mc_proto::buf::PacketBuf;
use std::collections::HashMap;
use std::time::Duration;

pub const CHICKEN: i32 = crate::data::entities::CHICKEN;
pub const COW: i32 = crate::data::entities::COW;
pub const PIG: i32 = crate::data::entities::PIG;
pub const RABBIT: i32 = crate::data::entities::RABBIT;
pub const SHEEP: i32 = crate::data::entities::SHEEP;
/// Entities that are not creatures at all: experience orbs, arrows.
const LIFELESS: [i32; 3] = [ENTITY_ITEM, crate::data::entities::EXPERIENCE_ORB, crate::data::entities::ARROW];

const SB_INTERACT: i32 = 22;
/// Furthest an animal may be (horizontally) for a hit.
const HIT_REACH: f64 = 3.0;
/// Another creature this close to the target is in the way of a sword sweep (vanilla: the target's
/// box grown by 1 block, so about 0.9 + 1 + 0.9 between centres on one axis, 2.7 on a diagonal).
const SWEEP: f64 = 2.7;

pub fn species_of(type_id: i32) -> Option<&'static str> {
    Some(match type_id {
        COW => "cow",
        PIG => "pig",
        SHEEP => "sheep",
        CHICKEN => "chicken",
        RABBIT => "rabbit",
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Beast {
    pub species: &'static str,
    pub pos: Vec3,
    pub baby: bool,
    /// A custom name: somebody's animal.
    pub named: bool,
    /// The sheep's wool byte: colour in the low four bits, 0x10 when sheared.
    pub wool: u8,
}

#[derive(Default)]
pub struct Animals {
    pub seen: HashMap<i32, Beast>,
    /// Every other creature-like entity (players, villagers, pets, monsters, ...).
    pub others: HashMap<i32, Vec3>,
}

#[derive(Default)]
struct Data {
    named: bool,
    baby: Option<bool>,
    wool: Option<u8>,
}

/// The fields of an entity data list this layer cares about, up to the first value it cannot skip.
fn read_data(b: &mut PacketBuf) -> Data {
    let mut out = Data::default();
    loop {
        let Ok(index) = b.read_u8() else { return out };
        if index == 0xff {
            return out;
        }
        let Ok(serializer) = b.read_varint() else { return out };
        match serializer {
            0 => match b.read_u8() {
                Ok(v) if index == 17 => out.wool = Some(v),
                Ok(_) => {}
                Err(_) => return out,
            },
            8 => match b.read_bool() {
                Ok(v) if index == 16 => out.baby = Some(v),
                Ok(_) => {}
                Err(_) => return out,
            },
            1 | 21 => {
                if b.read_varint().is_err() {
                    return out;
                }
            }
            3 => {
                if b.read_f32().is_err() {
                    return out;
                }
            }
            // optional text component: a present one is a name (and cannot be skipped here)
            6 => {
                if b.read_bool().unwrap_or(false) {
                    out.named = true;
                }
                return out;
            }
            _ => return out,
        }
    }
}

fn delta(b: &mut PacketBuf) -> Option<f64> {
    Some(f64::from(b.read_i16().ok()?) / 4096.0)
}

fn vec3(b: &mut PacketBuf) -> Option<Vec3> {
    Some(Vec3::new(b.read_f64().ok()?, b.read_f64().ok()?, b.read_f64().ok()?))
}

impl Animals {
    /// Apply an entity packet; other ids are ignored.
    pub fn apply(&mut self, id: i32, b: &mut PacketBuf) -> Option<()> {
        match id {
            CB_ADD_ENTITY => {
                let eid = b.read_varint().ok()?;
                b.read_uuid().ok()?;
                let kind = b.read_varint().ok()?;
                let pos = vec3(b)?;
                // a reused id must not inherit what the old entity was
                self.seen.remove(&eid);
                self.others.remove(&eid);
                match species_of(kind) {
                    Some(species) => drop(self.seen.insert(eid, Beast { species, pos, baby: false, named: false, wool: 0 })),
                    None if !LIFELESS.contains(&kind) => drop(self.others.insert(eid, pos)),
                    None => {}
                }
            }
            CB_SET_ENTITY_DATA => {
                let eid = b.read_varint().ok()?;
                if let Some(beast) = self.seen.get_mut(&eid) {
                    let d = read_data(b);
                    beast.named |= d.named;
                    beast.baby = d.baby.unwrap_or(beast.baby);
                    beast.wool = d.wool.unwrap_or(beast.wool);
                }
            }
            CB_MOVE_ENTITY_POS | CB_MOVE_ENTITY_POS_ROT => {
                let eid = b.read_varint().ok()?;
                let (dx, dy, dz) = (delta(b)?, delta(b)?, delta(b)?);
                let step = |p: &mut Vec3| *p = Vec3::new(p.x + dx, p.y + dy, p.z + dz);
                if let Some(a) = self.seen.get_mut(&eid) {
                    step(&mut a.pos);
                } else if let Some(p) = self.others.get_mut(&eid) {
                    step(p);
                }
            }
            CB_TELEPORT_ENTITY => {
                let eid = b.read_varint().ok()?;
                let to = vec3(b)?;
                if let Some(a) = self.seen.get_mut(&eid) {
                    a.pos = to;
                } else if let Some(p) = self.others.get_mut(&eid) {
                    *p = to;
                }
            }
            CB_REMOVE_ENTITIES => {
                for _ in 0..b.read_varint().ok().filter(|n| (0..=4096).contains(n))? {
                    let eid = b.read_varint().ok()?;
                    self.seen.remove(&eid);
                    self.others.remove(&eid);
                }
            }
            _ => {}
        }
        Some(())
    }

    /// Whether any other creature (or animal besides `except`) stands within sweep range of `at`.
    pub fn crowded(&self, at: Vec3, except: i32) -> bool {
        let near = |p: Vec3| at.horiz_dist(p) <= SWEEP && (at.y - p.y).abs() <= 3.0;
        self.others.values().any(|p| near(*p)) || self.seen.iter().any(|(id, a)| *id != except && near(a.pos))
    }
}

/// interact (use item on entity) with `hand` 0: feeding.
fn interact(entity: i32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(entity);
    b.write_varint(0);
    b.write_varint(0);
    b.write_bool(false);
    b
}

/// interact with the "attack" action; not sneaking.
fn attack(entity: i32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(entity);
    b.write_varint(1);
    b.write_bool(false);
    b
}

/// The weapon to swing and whether to sprint for the hit: a sword is kept off crowded animals by
/// sprinting (a knockback hit never sweeps), an axe never sweeps at all.
pub fn swing_plan<'a>(carried: &[&'a str], crowded: bool) -> (Option<&'a str>, bool) {
    let sword = best_weapon(carried, true);
    if !crowded {
        return (sword, false);
    }
    if sword.is_some_and(|s| s.ends_with("_sword")) {
        return (sword, true);
    }
    (best_weapon(carried, false), false)
}

impl Hands {
    /// The tracked animals within `radius` of the bot, nearest first.
    pub fn animals_near(&self, radius: f64) -> Vec<(i32, Beast)> {
        let feet = self.client.feet;
        let mut found: Vec<(f64, i32, Beast)> =
            self.animals.seen.iter().map(|(id, a)| (a.pos.dist(feet), *id, *a)).filter(|f| f.0 <= radius).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        found.into_iter().map(|f| (f.1, f.2)).collect()
    }

    fn weapons(&self) -> Vec<&'static str> {
        self.inv.player.slots[9..45].iter().flatten().map(|s| self.item_name(s.item)).collect()
    }

    /// One hit at the animal `id`, with the best weapon that is safe to swing: a sword only when
    /// nothing else stands next to the animal. Waits for the swing to charge again.
    pub fn strike_animal(&mut self, id: i32) -> Result<()> {
        self.apply();
        let Some(beast) = self.animals.seen.get(&id).copied() else { return fail("that animal is gone") };
        if beast.named {
            return fail("that animal has a name");
        }
        let feet = self.client.feet;
        if beast.pos.horiz_dist(feet) > HIT_REACH || (beast.pos.y - feet.y).abs() > 2.0 {
            return fail("the animal is out of reach");
        }
        let crowded = self.animals.crowded(beast.pos, id);
        let carried = self.weapons();
        let (weapon, sprint) = swing_plan(&carried, crowded);
        if let Some(w) = weapon {
            self.equip(w)?;
        }
        self.look(Vec3::new(beast.pos.x, beast.pos.y + 0.5, beast.pos.z))?;
        // a sprinting full-charge hit is a knockback hit, and vanilla never sweeps on those
        if sprint {
            self.client.set_sprint(true)?;
        }
        let sent = self.client.conn.send(SB_INTERACT, attack(id).as_slice());
        if sprint {
            self.client.set_sprint(false)?;
        }
        sent?;
        self.client.swing()?;
        self.idle(Duration::from_millis(u64::from(charge_ticks(weapon).max(4).unsigned_abs()) * 50))
    }

    /// Offer `item` to the animal `id`.
    pub fn feed_animal(&mut self, id: i32, item: &str) -> Result<()> {
        self.apply();
        let Some(beast) = self.animals.seen.get(&id).copied() else { return fail("that animal is gone") };
        if beast.named || beast.pos.horiz_dist(self.client.feet) > HIT_REACH {
            return fail("cannot feed that animal from here");
        }
        let before = self.count_of(item);
        self.equip(item)?;
        self.look(Vec3::new(beast.pos.x, beast.pos.y + 0.5, beast.pos.z))?;
        self.client.conn.send(SB_INTERACT, interact(id).as_slice())?;
        self.client.swing()?;
        let eaten = self.wait(Duration::from_millis(1500), |h| h.count_of(item) < before)?;
        self.apply();
        if eaten { Ok(()) } else { fail(format!("the animal did not take the {item}")) }
    }

    /// Right-click the top face of the block `p` holding `item`: a hoe on soil, seeds on
    /// farmland, bone meal on a crop. Succeeds when the block, the one above it or the item count changed.
    pub fn use_on_top(&mut self, item: &str, p: BlockPos) -> Result<()> {
        self.apply();
        let above = BlockPos::new(p.x, p.y + 1, p.z);
        let (was, was_above, count) = (self.block_name(p), self.block_name(above), self.count_of(item));
        self.equip(item)?;
        let point = Vec3::new(f64::from(p.x) + 0.5, f64::from(p.y) + 1.0, f64::from(p.z) + 0.5);
        self.look(point)?;
        self.client.use_item_on(p, Face::Up, cursor(p, point))?;
        let done = self.wait(Duration::from_millis(1500), |h| {
            h.block_name(p) != was || h.block_name(above) != was_above || h.count_of(item) < count
        })?;
        self.apply();
        if done { Ok(()) } else { fail(format!("{item} did nothing at {p:?}")) }
    }

    /// The `age` property of the block at `p`.
    pub fn age_at(&self, p: BlockPos) -> Option<u8> {
        let (_, props) = self.client.chunks.state(p).and_then(crate::state_ids::state_of)?;
        props.get("age")?.parse().ok()
    }
}

#[cfg(test)]
mod swing_tests {
    use super::*;

    #[test]
    fn a_sword_is_swung_sprinting_when_animals_crowd_the_target() {
        let bag = ["stone_axe", "iron_sword"];
        assert_eq!(swing_plan(&bag, false), (Some("iron_sword"), false));
        assert_eq!(swing_plan(&bag, true), (Some("iron_sword"), true));
        assert_eq!(swing_plan(&["stone_axe"], true), (Some("stone_axe"), false));
        assert_eq!(swing_plan(&[], true), (None, false));
    }

    #[test]
    fn only_neighbours_inside_the_sweep_box_crowd() {
        let mut a = Animals::default();
        a.others.insert(1, Vec3::new(2.0, 64.0, 0.0));
        assert!(a.crowded(Vec3::new(0.0, 64.0, 0.0), 9));
        assert!(!a.crowded(Vec3::new(6.0, 64.0, 0.0), 9));
    }
}

#[cfg(test)]
mod metadata_tests {
    use super::read_data;
    use mc_proto::buf::PacketBuf;

    /// 1.21.1 entity data: a sheep's wool is index 17 (a byte), the baby flag index 16 (a boolean),
    /// and index 15 is the mob flags byte, which must not be read as either.
    #[test]
    fn sheep_wool_is_index_17_and_the_baby_flag_is_index_16() {
        let mut b = PacketBuf::new();
        b.write_u8(16);
        b.write_varint(8);
        b.write_bool(true);
        b.write_u8(17);
        b.write_varint(0);
        b.write_u8(0x13);
        b.write_u8(0xff);
        let d = read_data(&mut b);
        assert_eq!(d.baby, Some(true));
        assert_eq!(d.wool, Some(0x13), "white is 0, the colour in the low four bits, 0x10 sheared");
    }

    #[test]
    fn the_mob_flags_byte_at_15_is_neither_baby_nor_wool() {
        let mut b = PacketBuf::new();
        b.write_u8(15);
        b.write_varint(0);
        b.write_u8(0x01);
        b.write_u8(0xff);
        let d = read_data(&mut b);
        assert_eq!((d.baby, d.wool), (None, None));
    }
}
