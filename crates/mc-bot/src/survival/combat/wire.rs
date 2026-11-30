//! 1.21.1 packets used by combat (layouts: docs/RE/combat.md).

use crate::world::Vec3;
use mc_proto::buf::PacketBuf;

pub const CB_ADD_ENTITY: i32 = 1;
pub const CB_LOGIN: i32 = 43;
pub const CB_RESPAWN: i32 = 71;
pub const CB_ENTITY_EVENT: i32 = 31;
pub const CB_EXPLODE: i32 = 32;
pub const CB_MOVE_POS: i32 = 46;
pub const CB_MOVE_POS_ROT: i32 = 47;
pub const CB_COMBAT_KILL: i32 = 60;
pub const CB_REMOVE_ENTITIES: i32 = 66;
pub const CB_SET_ENTITY_DATA: i32 = 88;
pub const CB_SET_ENTITY_MOTION: i32 = 90;
pub const CB_TELEPORT_ENTITY: i32 = 112;

pub const SB_CLIENT_COMMAND: i32 = 9;
pub const SB_INTERACT: i32 = 22;
pub const SB_PLAYER_ACTION: i32 = 36;
pub const SB_USE_ITEM: i32 = 57;

/// The ids combat needs on top of the survival layer's.
pub const WATCHED: &[i32] = &[
    CB_ADD_ENTITY, CB_ENTITY_EVENT, CB_EXPLODE, CB_MOVE_POS, CB_MOVE_POS_ROT, CB_COMBAT_KILL, CB_REMOVE_ENTITIES,
    CB_SET_ENTITY_DATA, CB_SET_ENTITY_MOTION, CB_TELEPORT_ENTITY,
    // the only two packets that name the dimension: without them a portal cannot be crossed
    CB_LOGIN, CB_RESPAWN,
];

/// The survival layer's tapped ids and [`WATCHED`] together.
pub const TAPPED: &[i32] = &[18, 19, 20, 21, 51, 83, 93, 100, 111, 34, 1, 31, 32, 43, 46, 47, 60, 66, 71, 88, 90, 95, 112];

pub fn vec3(b: &mut PacketBuf) -> Option<Vec3> {
    Some(Vec3::new(b.read_f64().ok()?, b.read_f64().ok()?, b.read_f64().ok()?))
}

pub fn add_entity(b: &mut PacketBuf) -> Option<(i32, i32, Vec3)> {
    let id = b.read_varint().ok()?;
    b.read_uuid().ok()?;
    let type_id = b.read_varint().ok()?;
    Some((id, type_id, vec3(b)?))
}

/// What follows the position in an add-entity packet: pitch, yaw, head yaw, data, then the
/// velocity in blocks per tick.
pub fn trailing_motion(b: &mut PacketBuf) -> Option<Vec3> {
    trailing(b).map(|t| t.1)
}

/// The same, with the yaw in degrees.
pub fn trailing(b: &mut PacketBuf) -> Option<(f32, Vec3)> {
    b.read_u8().ok()?;
    let yaw = f32::from(b.read_u8().ok()?) * 360.0 / 256.0;
    b.read_u8().ok()?;
    b.read_varint().ok()?;
    Some((yaw, Vec3::new(short(b, 8000.0)?, short(b, 8000.0)?, short(b, 8000.0)?)))
}

fn short(b: &mut PacketBuf, per_block: f64) -> Option<f64> {
    Some(f64::from(b.read_i16().ok()?) / per_block)
}

pub fn move_delta(b: &mut PacketBuf) -> Option<(i32, Vec3)> {
    let id = b.read_varint().ok()?;
    Some((id, Vec3::new(short(b, 4096.0)?, short(b, 4096.0)?, short(b, 4096.0)?)))
}

pub fn motion(b: &mut PacketBuf) -> Option<(i32, Vec3)> {
    let id = b.read_varint().ok()?;
    Some((id, Vec3::new(short(b, 8000.0)?, short(b, 8000.0)?, short(b, 8000.0)?)))
}

/// The velocity an explosion adds to the receiving player.
pub fn explosion_push(b: &mut PacketBuf) -> Option<Vec3> {
    vec3(b)?;
    b.read_f32().ok()?;
    let blocks = b.read_varint().ok().filter(|n| (0..=100_000).contains(n))?;
    for _ in 0..blocks * 3 {
        b.read_u8().ok()?;
    }
    let mut f = || b.read_f32().ok().map(f64::from);
    Some(Vec3::new(f()?, f()?, f()?))
}

pub fn id_list(b: &mut PacketBuf) -> Option<Vec<i32>> {
    let n = b.read_varint().ok().filter(|n| (0..=4096).contains(n))?;
    (0..n).map(|_| b.read_varint().ok()).collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DataValue {
    Byte(u8),
    Int(i32),
    Float(f32),
    Bool(bool),
    Other,
}

/// (index, value) pairs of entity data, up to the first value this reader cannot skip.
pub fn entity_data(b: &mut PacketBuf) -> Vec<(u8, DataValue)> {
    let mut out = Vec::new();
    while let Ok(index) = b.read_u8() {
        if index == 0xff {
            break;
        }
        let value = b.read_varint().ok().and_then(|serializer| match serializer {
            0 => b.read_u8().ok().map(DataValue::Byte),
            1 => b.read_varint().ok().map(DataValue::Int),
            3 => b.read_f32().ok().map(DataValue::Float),
            8 => b.read_bool().ok().map(DataValue::Bool),
            21 => b.read_varint().ok().map(|_| DataValue::Other),
            // optional text component and particle list: only the empty forms
            6 => b.read_bool().ok().filter(|p| !p).map(|_| DataValue::Other),
            18 => b.read_varint().ok().filter(|n| *n == 0).map(|_| DataValue::Other),
            _ => None,
        });
        let Some(value) = value else { break };
        out.push((index, value));
    }
    out
}

/// interact with the "attack" action; not sneaking.
pub fn attack(entity: i32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(entity);
    b.write_varint(1);
    b.write_bool(false);
    b
}

/// use_item with the off hand: raises the shield held there.
pub fn raise_shield(sequence: i32, yaw: f32, pitch: f32) -> PacketBuf {
    use_item(1, sequence, yaw, pitch)
}

/// use_item with the main hand: starts drawing a bow.
pub fn draw_bow(sequence: i32, yaw: f32, pitch: f32) -> PacketBuf {
    use_item(0, sequence, yaw, pitch)
}

fn use_item(hand: i32, sequence: i32, yaw: f32, pitch: f32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(hand);
    b.write_varint(sequence);
    b.write_f32(yaw);
    b.write_f32(pitch);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combat_join_learns_its_dimension() {
        // the live survival bot joined without these, so `dimension()` was `None` for the whole run
        for id in [CB_LOGIN, CB_RESPAWN] {
            assert!(TAPPED.contains(&id) && WATCHED.contains(&id), "packet {id}");
        }
        assert_eq!(CB_RESPAWN, crate::survival::nether::dimension::CB_RESPAWN);
    }

    #[test]
    fn every_needed_packet_is_tapped() {
        let mut needed = crate::survival::act::ids::TAPPED.iter().chain(WATCHED);
        assert!(needed.all(|id| TAPPED.contains(id)));
    }
}
