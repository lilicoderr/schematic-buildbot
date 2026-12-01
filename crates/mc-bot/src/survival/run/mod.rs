//! The autonomous gather loop: executes the planner's task graph (`survival::plan`) through a
//! [`Body`] until every material is carried or stored. See docs/SURVIVAL.md.

pub mod arbiter;
pub mod early_order;
pub mod barter_live;
pub mod body;
pub mod care;
mod care_run;
mod night;
mod night_bed;
mod night_mine;
#[cfg(test)]
mod night_tests;
#[cfg(test)]
mod protect_tests;
#[cfg(test)]
mod early_order_tests;
pub mod creeper;
pub mod endermen;
pub mod endermen_live;
pub mod ctx;
pub(crate) mod explore;
mod explore_land;
pub mod fight;
pub mod portal_live;
pub mod foodplan;
mod gates;
pub mod readiness;
mod find;
mod gather;
mod hands;
mod hands_chest;
mod hands_moves;
mod hunt;
mod farm;
pub mod grid;
pub mod ground;
pub mod guard;
mod make;
mod mine;
pub mod moves;
pub mod path;
pub mod protect;
pub mod death;
pub mod gear_pick;
pub mod junk;
pub mod vein;
mod recover;
mod wired;
mod replan;
pub mod runner;
pub mod safety;
mod stations;
pub mod structure;
pub mod state;
mod storage;
mod task;
mod travel;
pub mod water;
mod water_run;
#[cfg(test)]
mod water_tests;
pub mod wood;

pub use body::{Body, CraftJob, Fail, Res, SmeltJob};
pub use ctx::Run;
pub use guard::{Guard, NoGuard};
pub use runner::Outcome;
pub use state::State;
pub use task::out_of_reach;

#[cfg(test)]
pub(crate) mod mock;
#[cfg(test)]
mod mock_body;
#[cfg(test)]
mod mock_dig;
#[cfg(test)]
mod safety_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod stall_tests;
#[cfg(test)]
mod residual_tests;
#[cfg(test)]
mod wired_tests;
#[cfg(test)]
mod structure_tests;
#[cfg(test)]
mod hunt_tests;
#[cfg(test)]
mod care_run_tests;
#[cfg(test)]
mod worn_tests;
#[cfg(test)]
mod gates_tests;
#[cfg(test)]
mod endermen_tests;
