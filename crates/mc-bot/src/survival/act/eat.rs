//! Eating: select food, press "use", and keep holding until the server consumes it.

use super::error::{fail, Result};
use super::ids;
use super::session::Hands;
use super::tables::nutrition;
use mc_proto::buf::PacketBuf;
use std::time::Duration;

/// Food that harms: never eaten.
const HARMFUL: [&str; 5] = ["spider_eye", "poisonous_potato", "pufferfish", "chicken", "chorus_fruit"];
/// Owner's rule: rotten flesh is food when no better food is carried (the hunger effect is accepted).
const LAST_RESORT: &str = "rotten_flesh";
const FULL: i32 = 20;

/// use_item: hand, block action sequence, yaw, pitch.
pub fn use_item_packet(sequence: i32, yaw: f32, pitch: f32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(0); // main hand
    b.write_varint(sequence);
    b.write_f32(yaw);
    b.write_f32(pitch);
    b
}

/// The food to eat for `missing` hunger points: the biggest that fits, else the smallest.
pub fn choose_food<'a>(carried: &[&'a str], missing: i32) -> Option<&'a str> {
    let safe = carried.iter().copied().filter(|n| !HARMFUL.contains(n) && *n != LAST_RESORT);
    let valued: Vec<(&str, i32)> = safe.filter_map(|n| nutrition(n).map(|v| (n, i32::from(v)))).collect();
    let fitting = valued.iter().filter(|f| f.1 <= missing).max_by_key(|f| f.1);
    if let Some(food) = fitting.or_else(|| valued.iter().min_by_key(|f| f.1)).map(|f| f.0) {
        return Some(food);
    }
    carried.iter().copied().find(|n| *n == LAST_RESORT)
}

/// In a fight: a golden apple (regeneration, absorption) when badly hurt, else the usual choice.
pub fn choose_combat_food<'a>(carried: &[&'a str], missing: i32, health: f32) -> Option<&'a str> {
    if health < 12.0 {
        if let Some(apple) = carried.iter().copied().find(|n| *n == "golden_apple") {
            return Some(apple);
        }
    }
    choose_food(carried, missing)
}

impl Hands {
    pub fn food_available(&self) -> Option<&'static str> {
        let carried: Vec<&'static str> = self.inv.player.slots[9..45].iter().flatten().map(|s| self.item_name(s.item)).collect();
        choose_combat_food(&carried, FULL - self.vitals.food, self.vitals.health)
    }

    /// Eat one piece of food; returns its name. Fails when not hungry or nothing edible.
    pub fn eat(&mut self) -> Result<&'static str> {
        self.apply();
        if self.vitals.food >= FULL && !(self.vitals.health < 12.0 && self.food_available() == Some("golden_apple")) {
            return fail("not hungry");
        }
        let Some(food) = self.food_available() else { return fail("no food in the inventory") };
        self.equip(food)?;
        let before = self.count_of(food);
        self.client.seq += 1;
        let b = use_item_packet(self.client.seq, self.client.yaw, self.client.pitch);
        self.client.conn.send(ids::SB_USE_ITEM, b.as_slice())?;
        // eating takes 32 ticks; the bot stands still and keeps the item selected
        if !self.wait(Duration::from_secs(5), |h| h.count_of(food) < before)? {
            return fail(format!("the server did not consume the {food}"));
        }
        self.idle(Duration::from_millis(200))?;
        Ok(food)
    }

    /// Eat while hunger is below `threshold` and there is food. Returns the pieces eaten.
    pub fn eat_if_hungry(&mut self, threshold: i32) -> Result<u32> {
        let mut eaten = 0;
        self.apply();
        while self.vitals.food < threshold && self.food_available().is_some() && eaten < 8 {
            self.eat()?;
            eaten += 1;
        }
        Ok(eaten)
    }
}


impl Hands {
    /// Start a meal without waiting for it: select the food and press "use". Returns the food and
    /// how many of it were carried, or `None` when there is nothing to eat or no hunger.
    pub fn begin_eating(&mut self) -> Result<Option<(&'static str, i32)>> {
        self.apply();
        let Some(food) = self.food_available() else { return Ok(None) };
        if self.vitals.food >= FULL && food != "golden_apple" {
            return Ok(None);
        }
        self.equip(food)?;
        let before = self.count_of(food);
        self.client.seq += 1;
        let b = use_item_packet(self.client.seq, self.client.yaw, self.client.pitch);
        self.client.conn.send(ids::SB_USE_ITEM, b.as_slice())?;
        Ok(Some((food, before)))
    }

    /// Let go of the use key (player_action "release use item"): a meal not yet finished is
    /// cancelled and nothing is consumed.
    pub fn release_use(&mut self) -> Result<()> {
        self.client.seq += 1;
        let b = super::dig::dig_packet(5, crate::world::BlockPos::new(0, 0, 0), crate::world::Face::Down, 0);
        self.client.conn.send(ids::SB_PLAYER_ACTION, b.as_slice())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn food_choice_wastes_little_and_never_poisons() {
        let bag = ["apple", "cooked_beef", "rotten_flesh", "stick"];
        assert_eq!(choose_food(&bag, 10), Some("cooked_beef"));
        assert_eq!(choose_food(&bag, 5), Some("apple"));
        assert_eq!(choose_food(&bag, 1), Some("apple"));
        // owner's rule: rotten flesh is eaten when nothing better is carried
        assert_eq!(choose_food(&["rotten_flesh", "stick"], 10), Some("rotten_flesh"));
        assert_eq!(choose_food(&["rotten_flesh", "spider_eye"], 10), Some("rotten_flesh"));
        assert_eq!(choose_food(&["stick"], 10), None);
    }

    #[test]
    fn a_golden_apple_when_badly_hurt() {
        let bag = ["cooked_beef", "golden_apple"];
        assert_eq!(choose_combat_food(&bag, 10, 6.0), Some("golden_apple"));
        assert_eq!(choose_combat_food(&bag, 10, 15.0), Some("cooked_beef"));
        assert_eq!(choose_combat_food(&["rotten_flesh"], 10, 4.0), Some("rotten_flesh"));
    }

    #[test]
    fn use_item_layout() {
        let b = use_item_packet(3, 0.0, 0.0);
        assert_eq!(b.as_slice().len(), 10);
        assert_eq!(&b.as_slice()[..2], &[0, 3]);
    }
}
