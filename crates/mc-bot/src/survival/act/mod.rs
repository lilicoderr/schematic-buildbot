//! The survival action layer ("hands"), 1.21.1 only: inventory tracking, hotbar, digging,
//! picking up drops, placing, crafting, smelting and eating. Protocol notes and the server rules
//! behind the timings: docs/RE/inventory_dig.md.
//!
//! Ground only. Every action waits for the server's confirmation and fails instead of assuming.

pub mod animals;
pub mod boat;
pub mod boat_live;
pub mod bed;
pub mod boat_sail;
#[cfg(test)]
mod boat_tests;
pub mod click;
pub mod craft;
mod data_v767;
pub mod dig;
pub mod dig_time;
pub mod eat;
pub mod entities;
pub mod error;
pub mod gather;
pub mod hotbar;
pub mod navgrid;
pub mod ids;
pub mod inventory;
pub mod pickup;
pub mod place;
pub mod retry;
pub mod safety;
pub mod session;
pub mod slot;
pub mod smelt;
mod swim;
pub mod tables;
pub mod terrain;
pub mod walk;
pub mod wear;

pub use session::{Hands, Vitals};
