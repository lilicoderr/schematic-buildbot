//! Survival mode: plan what to gather and make (`plan`), the in-game actions (`act`), building
//! from supplies (`build`), fighting (`combat`), the autonomous gather loop (`run`), Nether
//! support (`nether`) and gathering and building as one job (`pipeline`) and finding and opening the End portal (`stronghold`).

pub mod act;
pub mod build;
pub mod combat;
pub mod dragon;
pub mod end;
pub mod goal;
pub mod nether;
pub mod pipeline;
pub mod plan;
pub mod run;
pub mod speedrun;
pub mod stronghold;
pub mod team;
pub mod moves;
#[cfg(test)]
mod dragon_e2e;
#[cfg(test)]
mod dragon_e2e_body;
#[cfg(test)]
mod dragon_e2e_nb;
#[cfg(test)]
mod dragon_e2e_far;
