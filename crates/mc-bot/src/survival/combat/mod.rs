//! PvE combat against zombies, skeletons, creepers and spiders (1.21.1). Players are never
//! targets. Server rules behind every constant: docs/RE/combat.md.

pub mod deadend;
pub mod dodge;
pub mod duel;
pub mod dodge_move;
pub mod fireball;
pub mod exposure;
pub mod projectile;
pub mod ring;
pub mod escape;
pub mod field;
pub mod grid;
pub mod mobdata;
pub mod mobs;
pub mod ranged;
pub mod sight;
pub mod spot;
pub mod gear;
pub mod position;
#[cfg(test)]
mod sim;
#[cfg(test)]
mod sim_blaze;
#[cfg(test)]
mod sim_bow;
#[cfg(test)]
mod sim_mobs;
#[cfg(test)]
mod sim_tests;
#[cfg(test)]
mod sim_dodge_tests;
pub mod survive;
pub mod tactics;
#[cfg(test)]
mod tactics_tests;
pub mod threat;
pub mod view;
pub mod block_tactics;
pub mod shelter;
pub mod body;
pub mod bowplay;
pub mod ready;
pub mod clutch_hook;
pub mod bed_live;
pub mod special;
pub mod end_live;
pub mod execute;
pub mod fighter;
pub mod kit;
pub mod supply;
pub mod supply_live;
#[cfg(test)]
mod supply_tests;
#[cfg(test)]
mod sim_supply;
pub mod run;
pub mod tracker;
pub mod wallin;
pub mod wire;
pub mod bucket;
pub mod breakout;
pub mod dig;
pub mod pillar;
pub mod planb;
pub mod planb_live;
#[cfg(test)]
mod sim_planb;
pub mod world_grid;
