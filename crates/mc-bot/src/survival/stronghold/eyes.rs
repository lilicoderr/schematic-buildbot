//! Eyes of ender: how many to carry, what crafting them takes, and following a thrown eye in
//! the server's entity packets (entity type 39 in 1.21.1, checked against minecraft-data).

use crate::survival::act::ids::*;
use crate::world::Vec3;
use mc_proto::buf::PacketBuf;
use std::collections::HashMap;

/// Registry id of `eye_of_ender` (minecraft-data pc/1.20.5 entities, used by 1.21.1).
pub const ENTITY_EYE: i32 = 39;
/// Eyes the portal may need: all twelve frames empty.
pub const FRAMES: i32 = 12;
/// A thrown eye breaks one time in five instead of dropping.
pub const SPARE: i32 = 2;
pub const TARGET: i32 = FRAMES + SPARE;
pub const EYE: &str = "ender_eye";

/// What is still missing to hold [`TARGET`] eyes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Shortfall {
    /// Eyes to craft now from what is carried.
    pub craft: i32,
    /// Blaze powder still needed (after crafting rods into powder is counted separately).
    pub powder: i32,
    pub pearls: i32,
    /// Blaze rods to turn into powder (two powder each) to cover `powder`.
    pub rods: i32,
}

/// Plan the crafting of eyes for `want` in the end: only throws that will not come back are
/// counted by the caller through `want`.
pub fn shortfall(want: i32, eyes: i32, powder: i32, pearls: i32, rods: i32) -> Shortfall {
    let need = (want - eyes).max(0);
    let craft = need.min(powder + 2 * rods).min(pearls);
    let powder_needed = (craft - powder).max(0);
    let rods_used = (powder_needed + 1) / 2;
    Shortfall { craft, powder: (need - powder - 2 * rods).max(0), pearls: (need - pearls).max(0), rods: rods_used }
}

impl Shortfall {
    pub fn done(&self) -> bool {
        self.craft == 0 && self.powder == 0 && self.pearls == 0
    }
}

/// Positions of every eye in flight, per entity id, in the order the server reported them.
#[derive(Default)]
pub struct Eyes {
    pub flights: HashMap<i32, Vec<Vec3>>,
    pub gone: Vec<i32>,
}

fn delta(b: &mut PacketBuf) -> Option<f64> {
    Some(f64::from(b.read_i16().ok()?) / 4096.0)
}

fn vec3(b: &mut PacketBuf) -> Option<Vec3> {
    Some(Vec3::new(b.read_f64().ok()?, b.read_f64().ok()?, b.read_f64().ok()?))
}

impl Eyes {
    /// Apply an entity packet; other ids and other entities are ignored.
    pub fn apply(&mut self, id: i32, b: &mut PacketBuf) -> Option<()> {
        match id {
            CB_ADD_ENTITY => {
                let eid = b.read_varint().ok()?;
                b.read_uuid().ok()?;
                if b.read_varint().ok()? == ENTITY_EYE {
                    self.flights.insert(eid, vec![vec3(b)?]);
                }
            }
            CB_MOVE_ENTITY_POS | CB_MOVE_ENTITY_POS_ROT => {
                let eid = b.read_varint().ok()?;
                if let Some(f) = self.flights.get_mut(&eid) {
                    let last = *f.last()?;
                    let (dx, dy, dz) = (delta(b)?, delta(b)?, delta(b)?);
                    f.push(Vec3::new(last.x + dx, last.y + dy, last.z + dz));
                }
            }
            CB_TELEPORT_ENTITY => {
                let eid = b.read_varint().ok()?;
                if let Some(f) = self.flights.get_mut(&eid) {
                    f.push(vec3(b)?);
                }
            }
            CB_REMOVE_ENTITIES => {
                for _ in 0..b.read_varint().ok().filter(|n| (0..=4096).contains(n))? {
                    let eid = b.read_varint().ok()?;
                    if self.flights.contains_key(&eid) {
                        self.gone.push(eid);
                    }
                }
            }
            _ => {}
        }
        Some(())
    }

    /// The newest eye (highest entity id) and its positions so far.
    pub fn newest(&self) -> Option<(i32, &[Vec3])> {
        self.flights.iter().max_by_key(|f| *f.0).map(|f| (*f.0, f.1.as_slice()))
    }

    pub fn forget(&mut self, eid: i32) {
        self.flights.remove(&eid);
        self.gone.retain(|&g| g != eid);
    }
}

/// The direction part of a flight: positions until the eye has covered `horizontal` blocks (or
/// all of them), so the arc at the end does not bend the line.
pub fn first_leg(positions: &[Vec3], horizontal: f64) -> Vec<Vec3> {
    let Some(start) = positions.first() else { return Vec::new() };
    let mut leg = vec![*start];
    for p in &positions[1..] {
        leg.push(*p);
        if (p.x - start.x).hypot(p.z - start.z) >= horizontal {
            break;
        }
    }
    leg
}

/// Whether a flight sinks toward the ground: the eye is over its stronghold (a far eye rises).
pub fn dives(positions: &[Vec3]) -> bool {
    let (Some(a), Some(z)) = (positions.first(), positions.last()) else { return false };
    positions.len() >= 3 && z.y < a.y - 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(eid: i32, kind: i32, at: (f64, f64, f64)) -> PacketBuf {
        let mut b = PacketBuf::new();
        b.write_varint(eid);
        b.write_uuid(1);
        b.write_varint(kind);
        b.write_f64(at.0);
        b.write_f64(at.1);
        b.write_f64(at.2);
        b
    }

    fn step(eid: i32, d: (i16, i16, i16)) -> PacketBuf {
        let mut b = PacketBuf::new();
        b.write_varint(eid);
        b.write_i16(d.0);
        b.write_i16(d.1);
        b.write_i16(d.2);
        b
    }

    #[test]
    fn target_keeps_a_spare_for_breakage() {
        assert_eq!(TARGET, 14);
    }

    #[test]
    fn shortfall_counts_rods_and_pearls() {
        // 14 wanted, 2 carried: 12 to craft, with 4 powder, 3 rods (6 powder) and 20 pearls
        let s = shortfall(14, 2, 4, 20, 3);
        assert_eq!(s.craft, 10);
        assert_eq!(s.rods, 3);
        assert_eq!(s.powder, 2);
        assert_eq!(s.pearls, 0);
        assert!(!s.done());
        assert!(shortfall(14, 14, 0, 0, 0).done());
        let none = shortfall(14, 0, 8, 5, 0);
        assert_eq!((none.craft, none.pearls, none.powder), (5, 9, 6));
    }

    #[test]
    fn follows_only_eyes() {
        let mut e = Eyes::default();
        e.apply(CB_ADD_ENTITY, &mut add(7, 58, (0.0, 64.0, 0.0)));
        assert!(e.flights.is_empty());
        e.apply(CB_ADD_ENTITY, &mut add(8, ENTITY_EYE, (10.0, 65.0, 20.0)));
        e.apply(CB_MOVE_ENTITY_POS, &mut step(8, (4096, 0, 8192)));
        e.apply(CB_MOVE_ENTITY_POS, &mut step(7, (4096, 0, 8192)));
        let (id, pos) = e.newest().unwrap();
        assert_eq!(id, 8);
        assert_eq!(pos.len(), 2);
        assert!((pos[1].x - 11.0).abs() < 1e-9 && (pos[1].z - 22.0).abs() < 1e-9);
    }

    #[test]
    fn a_sinking_eye_is_over_the_stronghold() {
        let p = |y: f64| Vec3::new(0.0, y, 0.0);
        assert!(dives(&[p(70.0), p(69.0), p(68.0)]));
        assert!(!dives(&[p(70.0), p(71.0), p(72.0)]));
        assert!(!dives(&[p(70.0)]));
    }

    #[test]
    fn first_leg_stops_after_the_wanted_distance() {
        let v = |x: f64| Vec3::new(x, 70.0, 0.0);
        let leg = first_leg(&[v(0.0), v(2.0), v(4.0), v(6.0), v(8.0)], 5.0);
        assert_eq!(leg.len(), 4);
        assert_eq!(first_leg(&[v(0.0)], 5.0).len(), 1);
    }
}
