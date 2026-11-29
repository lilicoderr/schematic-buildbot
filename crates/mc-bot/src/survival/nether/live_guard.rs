//! The live [`Host`]: the combat guard, then health, fire and lava. **Never run against a
//! real server yet.**

use super::body::NetherBody;
use super::guarded::{danger, Host};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::Hands;
use crate::survival::combat::fighter::Fighter;
use crate::survival::run::fight::CombatGuard;
use crate::survival::run::Guard;

pub struct LiveHost {
    pub fighter: Fighter,
    guard: CombatGuard,
    health: f32,
}

impl LiveHost {
    pub fn new(fighter: Fighter) -> Self {
        let health = fighter.hands.vitals.health;
        LiveHost { fighter, guard: CombatGuard::default(), health }
    }
}

impl Host for LiveHost {
    type Body = Hands;

    fn body(&self) -> &Hands {
        &self.fighter.hands
    }

    fn body_mut(&mut self) -> &mut Hands {
        &mut self.fighter.hands
    }

    fn watch(&mut self) -> Result<()> {
        self.fighter.hands.apply();
        self.fighter.hands.alive()?;
        if let Err(e) = self.guard.watch(&mut self.fighter) {
            return fail(format!("the combat guard stopped the job: {e:?}"));
        }
        let hands = &self.fighter.hands;
        let now = hands.vitals.health;
        let before = std::mem::replace(&mut self.health, now);
        match danger(hands, NetherBody::cell(hands), now, before) {
            Some(why) => fail(format!("stopping: {why}")),
            None => Ok(()),
        }
    }
}
