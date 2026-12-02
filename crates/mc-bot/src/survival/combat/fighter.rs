//! The live fighter: each client tick it reads the packets, decides, acts and moves.

use super::body::Body;
use super::deadend::is_dead_end;
use super::gear::{charge_ticks, weapon_stats};
use super::world_grid::WorldGrid;
use super::kit;
use super::tactics::{decide, ENGAGE};
use super::tracker::Tracker;
use super::view::{Decision, Memory, View, Why};
use super::wire;
use crate::nav::feet_cell;
use crate::survival::act::error::Result;
use crate::survival::act::Hands;

/// What happened during a fight.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub ticks: u32,
    pub swings: u32,
    pub kills: u32,
    pub damage_taken: f32,
    /// Times the bot started running away.
    pub flights: u32,
    /// Times the bot stepped into a dead-end cell.
    pub dead_end_entries: u32,
    pub walled_in: bool,
    pub blasts_fled: u32,
    /// Arrows loosed.
    pub arrows: u32,
    /// Hits the bot's shield stopped.
    pub blocks: u32,
    /// Hits that landed on a mob.
    pub hits: u32,
}

pub struct Fighter {
    pub hands: Hands,
    pub tracker: Tracker,
    pub body: Body,
    pub memory: Memory,
    pub stats: Stats,
    pub since_swing: i32,
    pub blocking: bool,
    /// Ticks the bow has been drawn.
    pub drawn: i32,
    pub sprinting: bool,
    pub trace: bool,
    /// When the carved pumpkin goes on in the End.
    pub pumpkin: super::end_live::PumpkinPolicy,
    /// Blocks block_tactics placed and may take down again (never any others).
    pub wall_blocks: Vec<crate::world::BlockPos>,
    /// Ticks into the meal in progress (0: not eating) and the food with the count before it.
    pub eating: i32,
    pub eat_item: Option<(&'static str, i32)>,
    /// The team this bot fights for, if any (reports sightings, calls for help).
    pub team: Option<(Box<dyn crate::survival::team::view::TeamView>, crate::survival::team::hook::Reporter)>,
    /// The longest a single decision took.
    pub slowest: std::time::Duration,
    teleports: u32,
    health: f32,
    /// Block placing is off until this tick count (the server refused one; every try costs a
    /// tick or more under fire) and the refusals in a row.
    pub place_ban_until: u32,
    pub place_fails: u32,
    /// Fall recovery state and the dimension (water buckets only work in the Overworld).
    pub recovery: crate::survival::moves::knock::Recovery,
    pub dim: crate::survival::moves::clutch::Dim,
    in_dead_end: bool,
    last_why: Option<Why>,
    /// Login and respawn packets `sense` set aside for a layer that tracks the dimension.
    pub dim_packets: std::collections::VecDeque<(i32, mc_proto::buf::PacketBuf)>,
    /// The dimension the last login or respawn packet named (`None` until one came).
    pub world_dim: Option<crate::survival::nether::dimension::Dim>,
}

impl Fighter {
    /// A block was refused: no block tactic is chosen for a while (longer after each refusal in
    /// a row), so the bot fights instead of standing still trying again.
    pub(super) fn placing_failed(&mut self) {
        self.place_fails += 1;
        self.place_ban_until = self.stats.ticks + 40 * self.place_fails.min(10);
    }

    pub fn join(addr: &str, host: &str, port: u16, name: &str) -> Result<Fighter> {
        Self::join_with(addr, host, port, name, wire::TAPPED, wire::WATCHED)
    }

    /// Join tapping and watching more than combat needs (the nether traveller adds the
    /// dimension packets).
    pub fn join_with(addr: &str, host: &str, port: u16, name: &str, tapped: &'static [i32], watch: &'static [i32]) -> Result<Fighter> {
        let hands = Hands::join_watching(addr, (host, port), name, tapped, watch)?;
        let body = Body::at(hands.client.feet);
        let (teleports, health) = (hands.client.teleports, hands.vitals.health);
        Ok(Fighter { hands, tracker: Tracker::default(), body, memory: Memory::default(), stats: Stats::default(), since_swing: 100, blocking: false, drawn: 0, sprinting: false, trace: false, pumpkin: Default::default(), wall_blocks: Vec::new(), eating: 0, eat_item: None, team: None, slowest: Default::default(), teleports, health, in_dead_end: false, place_ban_until: 0, place_fails: 0, last_why: None, dim_packets: Default::default(), world_dim: None, recovery: Default::default(), dim: crate::survival::moves::clutch::Dim::Overworld })
    }

    /// Take the server's position as the body's: after a teleport (death, rubber-band) or when
    /// another action moved the bot. Without it a stale body would overwrite the position with
    /// where the bot used to be and the server would see a huge jump.
    pub(super) fn resync_body(&mut self) {
        if self.hands.client.teleports != self.teleports {
            self.teleports = self.hands.client.teleports;
            self.body = Body::at(self.hands.client.feet);
        }
        if self.body.feet.dist(self.hands.client.feet) > 0.01 {
            self.body = Body::at(self.hands.client.feet);
        }
    }

    /// Feed the new packets to the tracker and take over what the server did to the bot.
    pub fn sense(&mut self) {
        self.hands.apply();
        let own = self.hands.client.entity_id;
        while let Some((id, mut body)) = self.hands.watched.pop_front() {
            if id == wire::CB_LOGIN || id == wire::CB_RESPAWN {
                let mut copy = body.clone();
                let dim = if id == wire::CB_LOGIN { crate::survival::nether::dimension::parse_login(&mut copy) } else { crate::survival::nether::dimension::parse_respawn(&mut copy) };
                if dim.is_some() {
                    self.world_dim = dim;
                }
                self.dim_packets.push_back((id, body));
                continue;
            }
            self.tracker.on_packet(own, id, &mut body);
        }
        self.resync_body();
        if let Some(v) = self.tracker.push.take() {
            self.body.push(v);
        }
        if let Some(blast) = self.tracker.blast_push.take().filter(|v| v.x != 0.0 || v.y != 0.0 || v.z != 0.0) {
            let v = self.body.vel;
            self.body.push(crate::world::Vec3::new(v.x + blast.x, v.y.max(0.0) + blast.y, v.z + blast.z));
        }
        let health = self.hands.vitals.health;
        self.stats.damage_taken += (self.health - health).max(0.0);
        self.health = health;
        self.stats.kills += self.tracker.killed.drain(..).count() as u32;
        self.stats.blocks += std::mem::take(&mut self.tracker.blocked);
        self.stats.hits += std::mem::take(&mut self.tracker.hurt_mobs);
        if std::mem::take(&mut self.tracker.shield_disabled) {
            self.blocking = false;
        }
    }

    /// One tick of standing still: gravity and the server's pushes still act on the body and the
    /// resulting position goes to the server. A server never drops a player by itself, so a
    /// bot that only reads packets between fights would hover over a removed floor.
    pub fn hold(&mut self) -> Result<()> {
        self.sense();
        let h = &mut self.hands;
        let grid = WorldGrid::new(h.client.ver.tables, &h.client.chunks, self.body.feet);
        self.body.step(&grid, (0.0, 0.0), false);
        h.client.feet = self.body.feet;
        h.client.send_pos_look(self.body.on_ground)?;
        self.hands.tick()
    }

    /// Decide on what the server has shown so far.
    pub fn think(&mut self) -> Decision {
        self.think_by(decide)
    }

    /// What to do about a ghast fireball in flight, while travelling (Done: nothing).
    pub fn fireball_decision(&mut self) -> Decision {
        self.think_by(|v, m| super::fireball::fireball_reaction(v, m).unwrap_or(Decision::Done))
    }

    fn think_by(&mut self, judge: impl FnOnce(&View, &mut Memory) -> Decision) -> Decision {
        let h = &self.hands;
        let grid = WorldGrid::new(h.client.ver.tables, &h.client.chunks, self.body.feet);
        let (mobs, bystanders, projectiles) = (self.tracker.mobs(), self.tracker.bystanders(), self.tracker.projectiles());
        let weapon = kit::held(h).filter(|w| weapon_stats(w).is_some());
        let view = View {
            grid: &grid,
            feet: self.body.feet,
            mobs: &mobs,
            bystanders: &bystanders,
            projectiles: &projectiles,
            me: super::supply::adjust(kit::strength(h), &super::supply_live::wear(h)),
            since_swing: self.since_swing,
            charge: charge_ticks(weapon),
            sweeping: weapon.is_some_and(|w| w.ends_with("_sword")),
            has_food: h.food_available().is_some(),
            blocks: if self.stats.ticks < self.place_ban_until { 0 } else { kit::blocks(h) },
            bow: kit::bow(h, self.drawn),
            eating: self.eating,
            wear: super::supply_live::wear(h),
        };
        let clock = std::time::Instant::now();
        let decision = judge(&view, &mut self.memory);
        let decided = clock.elapsed();
        if self.stats.ticks.is_multiple_of(5) {
            let inside = is_dead_end(&grid, feet_cell(self.body.feet));
            if inside && !self.in_dead_end && mobs.iter().any(|m| m.pos.dist(self.body.feet) < ENGAGE) {
                self.stats.dead_end_entries += 1;
            }
            self.in_dead_end = inside;
        }
        let why = match &decision {
            Decision::Move { why, .. } => Some(*why),
            _ => None,
        };
        if why != self.last_why {
            self.stats.flights += u32::from(why == Some(Why::Flee));
            self.stats.blasts_fled += u32::from(why == Some(Why::Blast));
        }
        self.last_why = why;
        if self.trace && self.stats.ticks.is_multiple_of(10) {
            let near: Vec<String> = mobs.iter().map(|m| format!("{:?}@{:.1}", m.kind(), m.pos.dist(self.body.feet))).collect();
            let short: String = format!("{decision:?}").chars().take(70).collect();
            eprintln!("{}ms t{} hp{:.0} feet({:.1},{:.1},{:.1}) {} | {short}", decided.as_millis(), self.stats.ticks, self.health, self.body.feet.x, self.body.feet.y, self.body.feet.z, near.join(" "));
        }
        decision
    }
}
