//! The combat hook. The loop calls the guard between moves and digs; the guard may take the
//! body for as long as a hostile is near (fight or flee) and hands it back afterwards.

use super::body::{Body, Res};

pub trait Guard<B: Body> {
    /// `Ok(true)`: the guard acted and the bot may have moved, so plans must be made again.
    fn watch(&mut self, body: &mut B) -> Res<bool>;

    /// Whether the loop may eat now (the arbiter says no while a duty above a meal holds).
    fn allows_eating(&self) -> bool {
        true
    }

    /// A line for the log when the winning duty changed.
    fn take_note(&mut self) -> Option<String> {
        None
    }
}

/// No combat handling (peaceful worlds, tests).
pub struct NoGuard;

impl<B: Body> Guard<B> for NoGuard {
    fn watch(&mut self, _body: &mut B) -> Res<bool> {
        Ok(false)
    }
}
