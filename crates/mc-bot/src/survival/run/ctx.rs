//! [`Run`]: the state every part of the loop works on.

use super::body::{Body, Fail, Res};
use super::guard::Guard;
use super::moves::Gear;
use super::state::State;
use super::wood::Woods;
use std::time::Instant;

/// Blocks the bot places under itself, cheapest first.
pub const SCAFFOLD: [&str; 8] =
    ["dirt", "netherrack", "andesite", "diorite", "granite", "tuff", "cobbled_deepslate", "cobblestone"];
const HUNGRY: i32 = 14;

pub type Hint = Box<dyn Fn(i32, i32) -> Option<(i32, i32)>>;

pub struct Run<B: Body> {
    pub body: B,
    pub guard: Box<dyn Guard<B>>,
    pub state: State,
    /// Which woods stand in for oak.
    pub woods: Woods,
    /// Making room: gathering goes on until the last slot.
    pub squeeze: bool,
    /// Where to look for wood, from the world seed the user gave: position to a place.
    pub wood_hint: Option<Hint>,
    pub log: Box<dyn FnMut(&str)>,
    /// The run stops (resumably) once this passes.
    pub deadline: Option<Instant>,
}

impl<B: Body> Run<B> {
    pub fn new(body: B, state: State) -> Self {
        Run {
            body,
            guard: Box::new(super::guard::NoGuard),
            state,
            woods: Woods::default(),
            squeeze: false,
            wood_hint: None,
            log: Box::new(|_| {}),
            deadline: None,
        }
    }

    pub fn say(&mut self, text: impl AsRef<str>) {
        (self.log)(text.as_ref());
    }

    pub fn gear(&self) -> Gear {
        let inv = self.body.carried();
        let tools = inv.tools.iter().map(|t| t.0.clone()).collect();
        let scaffold = SCAFFOLD.iter().filter_map(|s| inv.items.get(*s)).sum();
        Gear { tools, scaffold, may_dig: true }
    }

    pub fn scaffold_item(&self) -> Option<&'static str> {
        let inv = self.body.carried();
        SCAFFOLD.into_iter().find(|s| inv.items.get(*s).is_some_and(|n| *n > 0))
    }

    /// Between moves: stop in time, let the guard act, eat. `true`: re-plan the way.
    pub fn upkeep(&mut self) -> Res<bool> {
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(Fail::Lost("time limit reached".into()));
        }
        let moved = self.guard.watch(&mut self.body)?;
        if self.body.food() <= HUNGRY {
            match self.body.eat() {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(moved)
    }
}
