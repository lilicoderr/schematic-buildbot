//! [`Hands`]: a play connection plus the survival state (inventory, drops, health and food).

use super::entities::Drops;
use super::error::{fail, Result};
use super::ids;
use super::inventory::{Inventory, Window};
use crate::builder::{PlayClient, Tap};
use crate::world::{BlockPos, Vec3};
use mc_proto::buf::PacketBuf;
use std::time::{Duration, Instant};

/// Health and hunger as the server last reported them.
#[derive(Debug, Clone, Copy)]
pub struct Vitals {
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
}

pub struct Hands {
    pub client: PlayClient,
    pub inv: Inventory,
    pub drops: Drops,
    /// Eyes of ender in flight (see `survival::stronghold::eyes`).
    pub eyes: crate::survival::stronghold::eyes::Eyes,
    /// Animals and other creatures in sight (see `animals`).
    pub animals: super::animals::Animals,
    /// The boat being rowed (see `boat_live`).
    pub boats: super::boat_live::Boats,
    pub vitals: Vitals,
    /// The container the server just opened: (window id, menu type).
    pub(super) opened: Option<(i32, i32)>,
    /// Blocks this bot placed itself; gathering never takes them back.
    pub placed: std::collections::HashSet<BlockPos>,
    /// Cells the caller wants left alone (somebody's build): never gathered.
    pub protected: std::collections::HashSet<BlockPos>,
    /// How long [`Hands::smelt`] waits per item before it gives up and takes everything back.
    pub smelt_limit: Duration,
    /// Items the bot picked up, as (item id, count) in order.
    pub picked_up: Vec<(i32, i32)>,
    /// Packet ids copied into `watched` for another layer (combat); they must also be tapped.
    pub watch: &'static [i32],
    pub watched: std::collections::VecDeque<(i32, PacketBuf)>,
    /// Time of day from the last time packet (`None` before the first).
    pub day_time: Option<i64>,
    /// Rain is falling (game events 1 and 2).
    pub raining: bool,
    /// Air supply in ticks as the server last sent it for the bot's own entity (`None` until the
    /// first change: the server sends nothing while the bot stays out of water at full air).
    pub air: Option<i32>,
}

impl Hands {
    pub fn join(addr: &str, host: &str, port: u16, name: &str) -> Result<Self> {
        Self::join_watching(addr, (host, port), name, ids::TAPPED, &[])
    }

    /// Join tapping `tapped` (a superset of [`ids::TAPPED`]) and copying `watch` into `watched`
    /// from the first packet on.
    pub fn join_watching(addr: &str, (host, port): (&str, u16), name: &str, tapped: &'static [i32], watch: &'static [i32]) -> Result<Self> {
        let tap = Tap { ids: tapped, ..Default::default() };
        let (client, _) = PlayClient::join_tapped(addr, (host, port), name, ids::PROTOCOL, Some(tap))?;
        if client.ver.protocol != ids::PROTOCOL {
            return fail("survival actions are implemented for 1.21.1 only");
        }
        let mut hands = Self::new(client);
        hands.watch = watch;
        // a bot that logged out on the death screen joins dead: the health packet comes right
        // after the first position, so let it in before deciding, then ask for a respawn
        let settle = Instant::now() + Duration::from_millis(500);
        while Instant::now() < settle && hands.client.kicked.is_none() {
            hands.client.pump_once()?;
            hands.apply();
        }
        if hands.dead() {
            hands.come_back()?;
        }
        // the inventory and health follow the first position packet
        hands.wait(Duration::from_secs(5), |h| h.inv.state_id > 0)?;
        hands.idle(Duration::from_millis(1500))?;
        hands.client.land()?;
        hands.apply();
        Ok(hands)
    }

    pub fn new(client: PlayClient) -> Self {
        let vitals = Vitals { health: 20.0, food: 20, saturation: 5.0 };
        Hands { client, inv: Inventory::default(), drops: Drops::default(), eyes: Default::default(), animals: Default::default(), boats: Default::default(), vitals, opened: None, picked_up: Vec::new(), placed: Default::default(), protected: Default::default(), smelt_limit: super::smelt::PER_ITEM, watch: &[], watched: Default::default(), day_time: None, raining: false, air: None }
    }

    /// Apply the tapped packets to the survival state.
    pub fn apply(&mut self) {
        while let Some((id, mut body)) = self.client.tap.as_mut().and_then(|t| t.queue.pop_front()) {
            self.on_packet(id, &mut body);
        }
    }

    fn on_packet(&mut self, id: i32, b: &mut PacketBuf) {
        if self.watch.contains(&id) {
            self.watched.push_back((id, b.clone()));
        }
        if id == ids::CB_SET_ENTITY_DATA {
            self.on_own_air(&mut b.clone());
        }
        if id == crate::survival::nether::dimension::CB_RESPAWN {
            // a new player entity: the air of the old one says nothing about it
            self.air = None;
        }
        let ok = match id {
            ids::CB_CONTAINER_SET_CONTENT => self.inv.on_content(b),
            ids::CB_CONTAINER_SET_SLOT => self.inv.on_slot(b),
            ids::CB_CONTAINER_SET_DATA => self.inv.on_data(b),
            ids::CB_OPEN_SCREEN => self.on_open(b),
            ids::CB_CONTAINER_CLOSE => {
                self.inv.open = None;
                Some(())
            }
            ids::CB_SET_CARRIED_ITEM => b.read_i8().ok().map(|s| self.inv.selected = (s.max(0) as usize).min(8)),
            ids::CB_SET_HEALTH => self.on_health(b),
            ids::CB_SET_TIME => {
                // game time, then the time of day
                let day = b.read_i64().ok().and_then(|_| b.read_i64().ok());
                self.day_time = day.or(self.day_time);
                day.map(drop)
            }
            ids::CB_GAME_EVENT => {
                let (event, _) = (b.read_u8().ok(), b.read_f32().ok());
                match event {
                    Some(1) => self.raining = true,
                    Some(2) => self.raining = false,
                    _ => {}
                }
                Some(())
            }
            ids::CB_TAKE_ITEM_ENTITY => self.on_take(b),
            other => {
                self.animals.apply(other, &mut b.clone());
                self.eyes.apply(other, &mut b.clone());
                let me = self.client.entity_id;
                self.boats.apply(other, &mut b.clone(), me);
                self.drops.apply(other, b)
            }
        };
        let inventory = matches!(id, ids::CB_CONTAINER_SET_CONTENT | ids::CB_CONTAINER_SET_SLOT);
        if ok.is_none() && inventory {
            self.inv.unreadable += 1;
        }
    }

    fn on_open(&mut self, b: &mut PacketBuf) -> Option<()> {
        let id = b.read_varint().ok()?;
        let menu = b.read_varint().ok()?;
        self.inv.open = Some(Window { id, ..Default::default() });
        self.opened = Some((id, menu));
        Some(())
    }

    /// The server's air supply for the bot itself, from its own entity data (the server sends
    /// the bot's own changes to it: `TrackedEntity` sends to the player's connection too).
    fn on_own_air(&mut self, b: &mut PacketBuf) {
        if let Some(air) = own_air(self.client.entity_id, b) {
            self.air = Some(air);
        }
    }

    fn on_health(&mut self, b: &mut PacketBuf) -> Option<()> {
        let health = b.read_f32().ok()?;
        let food = b.read_varint().ok()?;
        self.vitals = Vitals { health, food, saturation: b.read_f32().ok()? };
        Some(())
    }

    fn on_take(&mut self, b: &mut PacketBuf) -> Option<()> {
        let entity = b.read_varint().ok()?;
        let collector = b.read_varint().ok()?;
        let amount = b.read_varint().ok()?;
        if collector == self.client.entity_id {
            if let Some(s) = self.drops.items.get(&entity).and_then(|d| d.stack) {
                self.picked_up.push((s.item, amount));
            }
        }
        Some(())
    }

    /// The server says the bot is dead: it logged out on the death screen (health 0 arrives
    /// before the first position), or it was killed just now.
    pub fn dead(&self) -> bool {
        self.client.is_dead() || matches!(self.client.kicked.as_deref(), Some("died") | Some("사망"))
    }

    /// Fail if the server disconnected the bot (or it died).
    pub fn alive(&self) -> Result<()> {
        match &self.client.kicked {
            Some(reason) => fail(format!("disconnected: {reason}")),
            None => Ok(()),
        }
    }

    /// One packet (or a short read timeout), applied.
    pub fn pump(&mut self) -> Result<()> {
        self.client.pump_once()?;
        self.apply();
        self.alive()
    }

    /// One 50 ms client tick.
    pub fn tick(&mut self) -> Result<()> {
        self.client.tick()?;
        self.apply();
        self.alive()
    }

    pub fn idle(&mut self, dur: Duration) -> Result<()> {
        let end = Instant::now() + dur;
        while Instant::now() < end {
            self.pump()?;
        }
        Ok(())
    }

    /// Pump until `done`; false when `limit` passed first.
    pub fn wait(&mut self, limit: Duration, done: impl Fn(&Self) -> bool) -> Result<bool> {
        let end = Instant::now() + limit;
        loop {
            self.apply();
            if done(self) {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            self.pump()?;
        }
    }

    pub fn feet(&self) -> Vec3 {
        self.client.feet
    }

    /// Name of the block at `p`; `None` while its chunk is not loaded.
    pub fn block_name(&self, p: BlockPos) -> Option<&'static str> {
        let state = self.client.chunks.state(p)?;
        self.client.ver.tables.block_of_state(state)
    }

    pub fn item_id(&self, name: &str) -> Result<i32> {
        match self.client.ver.tables.item_id(name) {
            Some(id) => Ok(id),
            None => fail(format!("unknown item {name}")),
        }
    }

    pub fn item_name(&self, id: i32) -> &'static str {
        usize::try_from(id).ok().and_then(|i| self.client.ver.tables.items.get(i)).copied().unwrap_or("?")
    }

    /// How many of `name` are in the inventory.
    pub fn count_of(&self, name: &str) -> i32 {
        self.client.ver.tables.item_id(name).map_or(0, |id| self.inv.count(id))
    }
}

/// The air supply that an entity data packet (`b`, after its id) sets for entity `me`: `None`
/// for another entity, or when the packet has no air value.
pub fn own_air(me: i32, b: &mut PacketBuf) -> Option<i32> {
    use crate::survival::combat::wire::{entity_data, DataValue};
    if b.read_varint().ok()? != me {
        return None;
    }
    entity_data(b).into_iter().find_map(|(index, value)| match (index, value) {
        (crate::data::entities::DATA_AIR_SUPPLY, DataValue::Int(air)) => Some(air),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::own_air;
    use mc_proto::buf::PacketBuf;

    /// Entity data as the server writes it: index, serializer id, value; 0xff ends it.
    fn entity_data(eid: i32, entries: &[(u8, i32, i32)]) -> PacketBuf {
        let mut b = PacketBuf::new();
        b.write_varint(eid);
        for &(index, serializer, value) in entries {
            b.write_u8(index);
            b.write_varint(serializer);
            b.write_varint(value);
        }
        b.write_u8(0xff);
        b
    }

    #[test]
    fn the_bots_own_air_is_read_from_its_entity_data() {
        // flags byte (serializer 0 = byte, here 0), then air (index 1, serializer 1 = int)
        let mut b = PacketBuf::new();
        b.write_varint(7);
        b.write_u8(0);
        b.write_varint(0);
        b.write_u8(0);
        b.write_u8(1);
        b.write_varint(1);
        b.write_varint(237);
        b.write_u8(0xff);
        assert_eq!(own_air(7, &mut b), Some(237));
    }

    #[test]
    fn another_entitys_air_and_packets_without_air_are_ignored() {
        assert_eq!(own_air(7, &mut entity_data(8, &[(1, 1, 150)])), None);
        assert_eq!(own_air(7, &mut entity_data(7, &[(0, 1, 3)])), None);
        assert_eq!(own_air(7, &mut entity_data(7, &[(1, 1, 300)])), Some(300));
    }
}
