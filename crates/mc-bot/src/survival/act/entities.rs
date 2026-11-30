//! Dropped items near the bot: where they are and what they hold.

use super::ids::*;
use super::slot::{read_stack, Stack};
use crate::world::Vec3;
use mc_proto::buf::PacketBuf;
use std::collections::HashMap;

/// Entity data index and serializer id of a dropped item's stack.
const ITEM_INDEX: u8 = crate::data::entities::DATA_ITEM;
const SERIALIZER_STACK: i32 = 7;

#[derive(Debug, Clone, Copy)]
pub struct Drop {
    pub pos: Vec3,
    /// Unknown until the server's entity data arrived (or if it could not be read).
    pub stack: Option<Stack>,
}

#[derive(Default)]
pub struct Drops {
    pub items: HashMap<i32, Drop>,
}

fn delta(b: &mut PacketBuf) -> Option<f64> {
    Some(f64::from(b.read_i16().ok()?) / 4096.0)
}

fn vec3(b: &mut PacketBuf) -> Option<Vec3> {
    Some(Vec3::new(b.read_f64().ok()?, b.read_f64().ok()?, b.read_f64().ok()?))
}

/// The item stack inside an item entity's data list, skipping the base entity fields.
fn stack_from_data(b: &mut PacketBuf) -> Option<Stack> {
    loop {
        let index = b.read_u8().ok()?;
        if index == 0xff {
            return None;
        }
        let serializer = b.read_varint().ok()?;
        match serializer {
            SERIALIZER_STACK if index == ITEM_INDEX => return read_stack(b)?,
            // byte, bool
            0 | 8 => {
                b.read_u8().ok()?;
            }
            // varint, pose
            1 | 21 => {
                b.read_varint().ok()?;
            }
            // optional text component: only the absent form is expected on items
            6 => {
                if b.read_bool().ok()? {
                    return None;
                }
            }
            _ => return None,
        }
    }
}

impl Drops {
    /// Apply an entity packet; other ids are ignored.
    pub fn apply(&mut self, id: i32, b: &mut PacketBuf) -> Option<()> {
        match id {
            CB_ADD_ENTITY => {
                let eid = b.read_varint().ok()?;
                b.read_uuid().ok()?;
                if b.read_varint().ok()? == ENTITY_ITEM {
                    self.items.insert(eid, Drop { pos: vec3(b)?, stack: None });
                }
            }
            CB_SET_ENTITY_DATA => {
                let eid = b.read_varint().ok()?;
                if let Some(d) = self.items.get_mut(&eid) {
                    d.stack = stack_from_data(b).or(d.stack);
                }
            }
            CB_MOVE_ENTITY_POS | CB_MOVE_ENTITY_POS_ROT => {
                let eid = b.read_varint().ok()?;
                if let Some(d) = self.items.get_mut(&eid) {
                    let (dx, dy, dz) = (delta(b)?, delta(b)?, delta(b)?);
                    d.pos = Vec3::new(d.pos.x + dx, d.pos.y + dy, d.pos.z + dz);
                }
            }
            CB_TELEPORT_ENTITY => {
                let eid = b.read_varint().ok()?;
                if let Some(d) = self.items.get_mut(&eid) {
                    d.pos = vec3(b)?;
                }
            }
            CB_REMOVE_ENTITIES => {
                for _ in 0..b.read_varint().ok().filter(|n| (0..=4096).contains(n))? {
                    self.items.remove(&b.read_varint().ok()?);
                }
            }
            _ => {}
        }
        Some(())
    }

    /// Ids of drops within `radius` of `at` holding one of `wanted` (any if empty), nearest first.
    pub fn near(&self, at: Vec3, radius: f64, wanted: &[i32]) -> Vec<i32> {
        let mut found: Vec<(f64, i32)> = self
            .items
            .iter()
            .filter(|(_, d)| wanted.is_empty() || d.stack.is_some_and(|s| wanted.contains(&s.item)))
            .map(|(id, d)| (d.pos.dist(at), *id))
            .filter(|f| f.0 <= radius)
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|f| f.1).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::act::slot::write_plain;

    #[test]
    fn tracks_an_item_from_spawn_to_removal() {
        let mut d = Drops::default();
        let mut add = PacketBuf::new();
        add.write_varint(40);
        add.write_uuid(1);
        add.write_varint(ENTITY_ITEM);
        for v in [1.5, 64.2, 2.5] {
            add.write_f64(v);
        }
        d.apply(CB_ADD_ENTITY, &mut add).unwrap();
        let mut data = PacketBuf::new();
        data.write_varint(40);
        data.write_u8(ITEM_INDEX);
        data.write_varint(SERIALIZER_STACK);
        write_plain(&mut data, Some((131, 1)));
        data.write_u8(0xff);
        d.apply(CB_SET_ENTITY_DATA, &mut data).unwrap();
        let mut mv = PacketBuf::new();
        mv.write_varint(40);
        for v in [4096, 0, -2048] {
            mv.write_i16(v);
        }
        d.apply(CB_MOVE_ENTITY_POS, &mut mv).unwrap();
        assert_eq!(d.items[&40].pos, Vec3::new(2.5, 64.2, 2.0));
        assert_eq!(d.near(Vec3::new(2.5, 64.0, 2.0), 3.0, &[131]), vec![40]);
        assert!(d.near(Vec3::new(2.5, 64.0, 2.0), 3.0, &[5]).is_empty());
        let mut rm = PacketBuf::new();
        rm.write_varint(1);
        rm.write_varint(40);
        d.apply(CB_REMOVE_ENTITIES, &mut rm).unwrap();
        assert!(d.items.is_empty());
    }
}
