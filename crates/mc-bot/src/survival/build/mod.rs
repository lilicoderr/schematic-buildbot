//! Building a slice plan in survival (1.21.1): blocks come from the inventory or supply chests,
//! scaffold is a cheap block that is accounted for up front, breaking it takes real dig time and
//! the drops are collected and used again. Ground only; no drop over three blocks.
//!
//! [`needs`] says what a plan costs, [`prepare`] checks it all before the first block, and
//! [`run`] builds, resuming from [`state`]. Limits: docs/SURVIVAL_BUILD.md.

pub mod excursion;
pub mod needs;
pub mod prepare;
pub mod restock;
pub mod run;
pub mod state;
pub mod steps;
pub mod supply;
