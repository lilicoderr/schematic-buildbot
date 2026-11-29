//! Survival mode: plan what to gather and make (`plan`), the in-game actions (`act`), building
//! from supplies (`build`), fighting (`combat`), the autonomous gather loop (`run`) and
//! gathering and building as one job (`pipeline`).

pub mod act;
pub mod build;
pub mod combat;
pub mod pipeline;
pub mod plan;
pub mod run;
