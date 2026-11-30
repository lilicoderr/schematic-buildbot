//! The real boat: watching the boat entity in the packet stream and [`Hands`] as a [`Wire`].

use super::boat::*;
use super::boat_sail::{sail, Wire};
use super::error::{fail, Result};
use super::ids::*;
use super::session::Hands;
use crate::world::{BlockPos, Vec3};
use mc_proto::buf::PacketBuf;
use std::io;
use std::time::Duration;

/// How far from the click the new boat may stand and still be ours.
const NEAR: f64 = 3.5;

/// The boat being launched and whether the server has the bot in it. The boat is the first
/// creature-like entity that appears near the clicked water once [`Boats::arm`] was called, so no
/// entity type id is needed.
#[derive(Default)]
pub struct Boats {
    origin: Option<Vec3>,
    pub boat: Option<(i32, Vec3)>,
    pub mounted: bool,
}

fn vec3(b: &mut PacketBuf) -> Option<Vec3> {
    Some(Vec3::new(
        b.read_f64().ok()?,
        b.read_f64().ok()?,
        b.read_f64().ok()?,
    ))
}

impl Boats {
    pub fn arm(&mut self, origin: Vec3) {
        *self = Boats {
            origin: Some(origin),
            ..Default::default()
        };
    }

    /// Apply an entity packet; `me` is the bot's own entity id.
    pub fn apply(&mut self, id: i32, b: &mut PacketBuf, me: i32) -> Option<()> {
        match id {
            CB_ADD_ENTITY if self.boat.is_none() => {
                let eid = b.read_varint().ok()?;
                b.read_uuid().ok()?;
                let kind = b.read_varint().ok()?;
                let pos = vec3(b)?;
                let lifeless = [
                    ENTITY_ITEM,
                    crate::data::entities::EXPERIENCE_ORB,
                    crate::data::entities::ARROW,
                ];
                if !lifeless.contains(&kind) && self.origin.is_some_and(|o| o.dist(pos) <= NEAR) {
                    self.boat = Some((eid, pos));
                }
            }
            CB_TELEPORT_ENTITY => {
                let eid = b.read_varint().ok()?;
                let to = vec3(b)?;
                if let Some(boat) = self.boat.as_mut().filter(|x| x.0 == eid) {
                    boat.1 = to;
                }
            }
            CB_REMOVE_ENTITIES => {
                for _ in 0..b.read_varint().ok().filter(|n| (0..=4096).contains(n))? {
                    let eid = b.read_varint().ok()?;
                    if self.boat.is_some_and(|x| x.0 == eid) {
                        (self.boat, self.mounted) = (None, false);
                    }
                }
            }
            CB_SET_PASSENGERS => {
                let (vehicle, riders) = read_passengers(b)?;
                if self.boat.is_some_and(|x| x.0 == vehicle) {
                    self.mounted = riders.contains(&me);
                }
            }
            _ => {}
        }
        Some(())
    }
}

impl Wire for Hands {
    fn send(&mut self, id: i32, body: PacketBuf) -> io::Result<()> {
        self.client.conn.send(id, body.as_slice())
    }
    fn tick(&mut self) -> io::Result<()> {
        Hands::tick(self)
    }
    fn look(&mut self, at: Vec3) -> io::Result<()> {
        Hands::look(self, at)
    }
    fn feet(&self) -> Vec3 {
        self.client.feet
    }
    fn water(&self, x: i32, y: i32, z: i32) -> bool {
        self.block_name(BlockPos::new(x, y, z)) == Some("water")
    }
    fn arm(&mut self, origin: Vec3) {
        self.boats.arm(origin);
    }
    fn boat(&self) -> Option<(i32, Vec3)> {
        self.boats.boat
    }
    fn mounted(&self) -> bool {
        self.boats.mounted
    }
    fn sneak(&mut self, on: bool) -> io::Result<()> {
        self.client.set_sneak(on)?;
        self.apply();
        Ok(())
    }
    fn pick_up(&mut self) -> io::Result<()> {
        let items: Vec<i32> = self
            .boat_items()
            .iter()
            .filter_map(|n| self.item_id(n).ok())
            .collect();
        self.collect(&items, 6.0, Duration::from_secs(6)).map(drop)
    }
}

impl Hands {
    /// The boat item carried, if any (not a chest boat).
    fn boat_in_bag(&self) -> Option<&'static str> {
        let names = self.inv.player.slots[9..45]
            .iter()
            .flatten()
            .map(|s| self.item_name(s.item));
        names
            .into_iter()
            .find(|n| (n.ends_with("_boat") || *n == "bamboo_raft") && !n.contains("chest"))
    }

    fn boat_items(&self) -> Vec<&'static str> {
        self.boat_in_bag()
            .into_iter()
            .chain(["oak_boat", "bamboo_raft"])
            .collect()
    }

    /// Craft a boat from five planks at a crafting table put down next to the bot.
    fn make_boat(&mut self) -> Result<&'static str> {
        let slots = self.inv.player.slots[9..45].iter().flatten();
        let planks = slots
            .map(|s| self.item_name(s.item))
            .find(|n| n.ends_with("_planks") && self.count_of(n) >= 5);
        let Some(planks) = planks else {
            return fail("no planks for a boat");
        };
        let Some(boat) = boat_for(planks) else {
            return fail(format!("{planks} make no boat"));
        };
        if self.count_of("crafting_table") < 1 {
            return fail("no crafting table to build the boat on");
        }
        let table = self.place_nearby("crafting_table")?;
        let row = [planks, "", planks];
        self.craft_table(table, &[&row, &[planks, planks, planks]], &boat, 1)?;
        Ok(self.item_name(self.item_id(&boat)?))
    }

    /// Row toward (x, z) and come ashore; the boat is picked up again.
    pub fn row_across(&mut self, x: i32, z: i32) -> Result<()> {
        self.apply();
        let boat = match self.boat_in_bag() {
            Some(b) => b,
            None => self.make_boat()?,
        };
        self.equip(boat)?;
        sail(self, f64::from(x) + 0.5, f64::from(z) + 0.5).map(drop)
    }
}
