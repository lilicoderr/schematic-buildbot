//! Nether support (1.21.1): obsidian, portals, dimension changes, safe movement and
//! Nether gathering. Pure logic over [`world::View`] plus executors over [`body::NetherBody`].
//! Server rules behind the constants: docs/RE/nether.md. **Not live-tested.**

pub mod body;
pub mod barter;
pub mod blaze;
pub mod blaze_run;
pub mod bridge;
pub mod cast_frame;
pub mod crossing;
pub mod dimension;
pub mod fighter_body;
pub mod fortress;
pub mod frame;
pub mod guarded;
pub mod hazard;
pub mod hints;
pub mod hook;
pub mod lava;
pub mod live;
pub mod live_guard;
pub mod materials;
pub mod memory;
pub mod obsidian;
pub mod obsidian_run;
pub mod overlay;
pub mod policy;
pub mod portal_build;
pub mod portal_link;
pub mod refill;
pub mod report;
pub mod route;
pub mod run;
pub mod run_frame;
pub mod safety;
pub mod search;
pub mod transit;
pub mod travel;
pub mod world;

#[cfg(test)]
mod obsidian_tests;
#[cfg(test)]
mod tests_barter;
#[cfg(test)]
mod tests_build;
#[cfg(test)]
mod tests_cast;
#[cfg(test)]
mod tests_guard;
#[cfg(test)]
mod tests_lava;
#[cfg(test)]
mod tests_live;
#[cfg(test)]
mod tests_review;
#[cfg(test)]
mod tests_safety;
#[cfg(test)]
mod tests_search;
#[cfg(test)]
mod tests_transit;
#[cfg(test)]
mod tests_travel_safety;
