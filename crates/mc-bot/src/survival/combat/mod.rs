//! PvE combat against zombies, skeletons, creepers and spiders (1.21.1). Players are never
//! targets. Server rules behind every constant: docs/RE/combat.md.

pub mod deadend;
pub mod escape;
pub mod field;
pub mod grid;
pub mod mobs;
pub mod sight;
pub mod spot;
pub mod gear;
pub mod position;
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
