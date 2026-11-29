//! The live [`Host`]: the combat guard, then health, fire and lava. **Never run against a
//! real server yet.**

use super::body::NetherBody;
use super::guarded::{danger, Host};
use super::policy::{enter_structure, piglins_calm, structure, Strength};
use crate::survival::run::gear_pick::{best_sword, worn_points};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::Hands;
use crate::survival::combat::fighter::Fighter;
use crate::survival::run::fight::CombatGuard;
use crate::survival::run::Guard;

pub struct LiveHost {
    pub fighter: Fighter,
    guard: CombatGuard,
    health: f32,
    calls: u32,
}

impl LiveHost {
    pub fn new(fighter: Fighter) -> Self {
        let health = fighter.hands.vitals.health;
        let mut fighter = fighter;
        // armor on (a golden piece keeps piglins calm); a failure only means it stays off
        let _ = fighter.hands.wear_best();
        LiveHost { fighter, guard: CombatGuard::default(), health, calls: 0 }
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
        self.calls += 1;
        if self.calls % 40 == 1 {
            if let Some(why) = self.structure_ahead() {
                return fail(format!("stopping: {why}"));
            }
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

impl LiveHost {
    /// A fortress or bastion around the bot that it is not strong enough for.
    fn structure_ahead(&self) -> Option<String> {
        let hands = &self.fighter.hands;
        let count = |names: &[&str]| NetherBody::find(hands, names, 24).len() as u32;
        let found = structure(count(&["nether_bricks"]), count(&["polished_blackstone_bricks"]), count(&["gilded_blackstone"]))?;
        let worn: Vec<&str> = (5..9).filter_map(|i| hands.inv.player.slots[i]).map(|s| hands.item_name(s.item)).collect();
        let sword = best_sword(&crate::survival::act::wear::carried(hands)).is_some();
        let me = Strength {
            armor_points: worn_points(&worn),
            health: hands.vitals.health,
            has_sword: sword,
            golden_armor: piglins_calm(&worn),
        };
        (!enter_structure(found, &me)).then(|| format!("{found:?} ahead and the bot is not strong enough for it"))
    }
}
