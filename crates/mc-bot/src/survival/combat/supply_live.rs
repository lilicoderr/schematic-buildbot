//! The live side of supply.rs: reading wear and food off the inventory, swapping to a sturdy
//! weapon, picking arrows up after a fight.

use super::gear::{armor_piece, weapon_stats};
use super::kit;
use super::supply::{self, Dur, Supply, Tactic, Wear};
use super::view::{Decision, View, Why};
use super::{escape::retreat_path, fighter::Fighter};
use crate::nav::feet_cell;
use crate::survival::act::tables;
use crate::survival::act::Hands;
use std::time::Duration;

const ARROWS: [&str; 3] = ["arrow", "spectral_arrow", "tipped_arrow"];

fn dur_at(h: &Hands, slot: usize) -> Option<(&'static str, Option<Dur>)> {
    let s = h.inv.player.slots.get(slot).copied().flatten()?;
    let name = h.item_name(s.item);
    Some((name, tables::max_damage(name).map(|m| Dur::new(i32::from(m), s.damage))))
}

fn worst(it: impl Iterator<Item = Option<Dur>>) -> Option<Dur> {
    it.flatten().min_by(|a, b| a.fraction().total_cmp(&b.fraction()))
}

/// Durability of every kind of gear and the food carried.
pub fn wear(h: &Hands) -> Wear {
    let items: Vec<(&str, Option<Dur>)> = (5..46).filter_map(|i| dur_at(h, i).map(|x| (x.0, x.1))).collect();
    let of = |f: &dyn Fn(&str) -> bool| worst(items.iter().filter(|x| f(x.0)).map(|x| x.1));
    let weapons: Vec<(&str, Option<Dur>)> = (9..45).filter_map(|i| dur_at(h, i)).filter(|x| weapon_stats(x.0).is_some()).collect();
    let best = supply::pick_weapon(&weapons);
    let at = weapons.iter().position(|x| Some(x.0) == best);
    let weapon = at.and_then(|i| weapons[i].1);
    let spare_weapon = weapons.iter().enumerate().any(|(i, x)| Some(i) != at && x.1.is_none_or(|d| d.left > supply::SWAP_AT));
    let meals = (9..45).filter_map(|i| dur_at(h, i)).filter(|x| tables::nutrition(x.0).is_some()).count() as i32;
    let counted: i32 = (9..45).filter_map(|i| h.inv.player.slots.get(i).copied().flatten()).filter_map(|s| tables::nutrition(h.item_name(s.item)).map(|n| i32::from(n) * s.count)).sum();
    Wear {
        weapon,
        spare_weapon,
        shield: of(&|n| n == "shield"),
        armor: worst((5..9).filter_map(|i| dur_at(h, i)).filter(|x| armor_piece(x.0).is_some()).map(|x| x.1)),
        bow: of(&|n| n == "bow"),
        pickaxe: of(&|n| n.ends_with("_pickaxe")),
        carried_food: counted,
        meals,
        lava_bucket: h.count_of("lava_bucket") > 0,
    }
}

/// The best weapon that is not about to break, for `equip`.
pub fn sturdy_weapon(h: &Hands) -> Option<&'static str> {
    let weapons: Vec<(&'static str, Option<Dur>)> = (9..45).filter_map(|i| dur_at(h, i)).filter(|x| weapon_stats(x.0).is_some()).collect();
    supply::pick_weapon(&weapons)
}

/// Starving into a crowd: with four or more mobs not yet close and too little food for a long
/// fight, walk away instead of starting it.
pub fn withdraw(v: &View, targets: &[&crate::survival::combat::mobs::Hostile]) -> Option<Decision> {
    let near = targets.iter().map(|m| v.feet.dist(m.pos)).fold(f64::MAX, f64::min);
    if near < 8.0 || Supply::of(v).can_afford(Tactic::LongFight { mobs: targets.len() as i32 }) {
        return None;
    }
    let path = retreat_path(v.grid, feet_cell(v.feet), v.mobs, 12).filter(|p| p.len() > 1)?;
    Some(Decision::Move { path, face: None, sprint: false, why: Why::Flee })
}

impl Fighter {
    /// After a won fight: pick up the arrows lying about (drops within 16 blocks). Returns how
    /// many arrows the inventory gained.
    pub fn recover_arrows(&mut self) -> i32 {
        let ids: Vec<i32> = ARROWS.iter().filter_map(|n| self.hands.item_id(n).ok()).collect();
        let before = kit::arrows(&self.hands);
        let _ = self.hands.collect(&ids, 16.0, Duration::from_secs(6));
        kit::arrows(&self.hands) - before
    }
}
