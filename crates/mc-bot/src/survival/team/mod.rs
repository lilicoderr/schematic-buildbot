//! Team layer: several bots cooperate as builders, guards, gatherers, farmers and haulers.
//!
//! Everything here is pure logic with a logical clock (`Tick`), so it is deterministic and
//! tested without a server. One [`coord::Coordinator`] owns the shared state (task board,
//! resource ledger, danger board, role allocator, help desk); bots talk to it with [`msg`]
//! messages over any [`msg::Transport`]. The combat layer sees the team only through the
//! [`view::TeamView`] trait.

pub mod alloc;
pub mod board;
pub mod cli;
pub mod coop;
pub mod coord;
pub mod hook;
pub mod danger;
pub mod ledger;
pub mod msg;
pub mod remote;
pub mod runner;
pub mod split;
pub mod tcp;
pub mod transport;
pub mod view;

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod sim_tests;
#[cfg(test)]
mod tcp_tests;
#[cfg(test)]
mod unit_tests;

pub type BotId = u32;
pub type TaskId = u32;
pub type Tick = u64;
pub type Pos = (i32, i32, i32);

pub fn dist2(a: Pos, b: Pos) -> i64 {
    let d = |p: i32, q: i32| i64::from(p - q).pow(2);
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Builder,
    Guard,
    Gatherer,
    Miner,
    Farmer,
    Hauler,
}

impl Role {
    pub const ALL: [Role; 6] = [Role::Builder, Role::Guard, Role::Gatherer, Role::Miner, Role::Farmer, Role::Hauler];

    pub fn name(self) -> &'static str {
        match self {
            Role::Builder => "builder",
            Role::Guard => "guard",
            Role::Gatherer => "gatherer",
            Role::Miner => "miner",
            Role::Farmer => "farmer",
            Role::Hauler => "hauler",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.name() == s)
    }
}

/// What a role does right now (night and danger change this without changing the role).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Work,
    Shelter,
}

/// What one bot can do: gear, health, tools, where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caps {
    pub pos: Pos,
    pub health: f32,
    pub food: u8,
    pub armor: u8,
    pub sword: bool,
    pub bow: bool,
    pub pickaxe: bool,
    pub axe: bool,
    pub hoe: bool,
}

impl Default for Caps {
    fn default() -> Self {
        Caps { pos: (0, 0, 0), health: 20.0, food: 20, armor: 0, sword: false, bow: false, pickaxe: false, axe: false, hoe: false }
    }
}

impl Caps {
    /// How well this bot fits a role (higher is better, 0 means unfit).
    pub fn score(&self, role: Role) -> i32 {
        let hp = (self.health.clamp(0.0, 20.0) * 2.0) as i32;
        match role {
            Role::Guard if self.health < 8.0 => 0,
            Role::Guard => 10 + hp + i32::from(self.armor) * 3 + if self.sword { 40 } else { 0 } + if self.bow { 15 } else { 0 },
            Role::Builder => 20 + hp / 2,
            Role::Miner => 10 + if self.pickaxe { 40 } else { 0 } + i32::from(self.armor),
            Role::Gatherer => 10 + if self.pickaxe { 20 } else { 0 } + if self.axe { 10 } else { 0 },
            Role::Farmer => 10 + if self.hoe { 30 } else { 0 },
            Role::Hauler => 15 + i32::from(self.food) / 4,
        }
    }
}
