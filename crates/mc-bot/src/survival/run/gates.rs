//! The food and readiness gates applied to a run: no going (further) down without food and kit,
//! up again when the food runs low, a sheltered rest when vulnerable at depth, and hunting to
//! stock up before the work goes underground.

use super::body::{soft, Body, Res};
use super::care::vulnerable;
use super::ctx::Run;
use super::foodplan::{food_units, meals_missing, need, stocked, underground_bound, Stage};
use super::readiness::{is_depth, kit_of, missing};
use std::collections::BTreeMap;

/// Cooked items asked for in one stocking round.
const STOCK_CAP: u32 = 6;

impl<B: Body> Run<B> {
    /// `Err(soft)` when exploring underground at `level` is not allowed now; below the food floor
    /// or when vulnerable at depth the bot first goes up or rests in a sealed niche.
    pub(super) fn depth_gate(&mut self, level: i32) -> Res<()> {
        let inv = self.body.carried();
        if self.gates.food && !stocked(Stage::Underground, &inv) {
            if self.underground() {
                self.say(format!("food stock {} below {}: back up to the surface", food_units(&inv), need(Stage::Underground).0));
                self.surface_first()?;
            }
            return soft("food stock too low to go underground");
        }
        if self.gates.readiness && is_depth(level) {
            if vulnerable(self.body.armor_points(), self.body.health()) {
                if self.underground() {
                    self.say("vulnerable at depth: sheltering and healing first");
                    self.hurt = true;
                    self.mind_health()?;
                }
                return soft("too vulnerable for depth");
            }
            let lacking = missing(&kit_of(&inv, self.body.armor_points(), self.body.has_shield()));
            if !lacking.is_empty() {
                return soft(format!("not ready for depth, missing {}", lacking.join(", ")));
            }
        }
        Ok(())
    }

    /// Work that goes underground with less than the wanted food stocked: hunt (and cook) first.
    /// `None`: carry on with the plan.
    pub(super) fn stock_first(&self, wanted: &BTreeMap<String, u32>) -> Option<BTreeMap<String, u32>> {
        if !self.gates.food || !underground_bound(wanted) {
            return None;
        }
        let n = meals_missing(Stage::Underground, &self.body.carried(), STOCK_CAP);
        if n == 0 {
            return None;
        }
        self.prey_meal(n)
    }
}
