//! Bridging and clutching: crossing void, lava and water by placing blocks under the bot's own
//! feet, and surviving falls. Vanilla-legal only: one move per tick, placements on faces in
//! reach and in sight, no hovering. Pure planners (tested on a simulated world) plus a live
//! driver for the `bridge_trial` example.

pub mod bridge;
pub mod clutch;
pub mod gap;
pub mod knock;
pub mod live;
pub mod phys;
#[cfg(test)]
pub mod sim;
#[cfg(test)]
mod sim_tests;
