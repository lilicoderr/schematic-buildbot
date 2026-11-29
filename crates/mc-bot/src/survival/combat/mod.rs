//! PvE combat against zombies, skeletons, creepers and spiders (1.21.1). Players are never
//! targets. Server rules behind every constant: docs/RE/combat.md.

pub mod deadend;
pub mod escape;
pub mod field;
pub mod grid;
pub mod mobs;
pub mod shun;
pub mod sight;
pub mod spot;
pub mod gear;
#[cfg(test)]
mod hazard_tests;
pub mod position;
#[cfg(test)]
mod sim;
#[cfg(test)]
mod sim_mobs;
#[cfg(test)]
mod sim_tests;
#[cfg(test)]
mod sim_world;
#[cfg(test)]
mod sweep;
#[cfg(test)]
mod sweep_tests;
pub mod survive;
pub mod tactics;
#[cfg(test)]
mod tactics_tests;
pub mod threat;
pub mod view;
pub mod body;
pub mod execute;
pub mod fighter;
pub mod kit;
pub mod run;
pub mod tracker;
pub mod wallin;
pub mod wire;
pub mod world_grid;
