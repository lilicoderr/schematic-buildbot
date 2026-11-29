//! The live [`BarterBody`]: a [`Fighter`] (hands plus mob tracker) trading with piglins.
//! **Not live-tested.**

use super::body::{soft, Body, Res};
use super::hands::sorted;
use crate::nav::{cell_feet, feet_cell, Cell};
use crate::survival::act::click::Click;
use crate::survival::combat::fighter::Fighter;
use crate::survival::combat::mobs::MobKind;
use crate::survival::nether::barter::{gap, BarterBody, Piglin, Scene, HOGLIN, PIGLIN, PIGLIN_BRUTE, TOSS_RANGE, ZOGLIN};
use crate::survival::run::gear_pick::SLOTS;
use crate::world::{BlockPos, Vec3};

const ARMOR_START: usize = 5;

pub struct LiveBarter<'a>(pub &'a mut Fighter);

impl BarterBody for LiveBarter<'_> {
    fn feet(&self) -> Cell { Body::feet(&self.0.hands) }
    fn health(&self) -> f32 { self.0.hands.vitals.health }
    fn count(&self, item: &str) -> u32 { self.0.hands.count_of(item).max(0) as u32 }
    fn gold_armor_worn(&self) -> bool {
        let h = &self.0.hands;
        (ARMOR_START..ARMOR_START + 4).any(|s| h.inv.player.slots[s].is_some_and(|x| h.item_name(x.item).starts_with("golden_")))
    }
    fn wear_gold(&mut self) -> Res<()> {
        let h = &mut self.0.hands;
        h.apply();
        let found = (9..45).find_map(|s| {
            let name = h.inv.player.slots[s].map(|x| h.item_name(x.item))?;
            let i = SLOTS.iter().position(|p| name == format!("golden_{p}"))?;
            Some((s, i))
        });
        let Some((src, i)) = found else { return soft("no golden armor carried") };
        // whatever is worn there goes back to the inventory first
        if h.inv.player.slots[ARMOR_START + i].is_some() {
            let r = h.click(ARMOR_START + i, Click::Shift);
            sorted(h, r)?;
            h.apply();
        }
        let r = h.click(src, Click::Shift);
        sorted(h, r)
    }
    fn scene(&self) -> Scene {
        let mut s = Scene::default();
        for m in self.0.tracker.mobs() {
            let at = feet_cell(m.pos);
            match m.kind() {
                MobKind::Other(PIGLIN) => s.piglins.push(Piglin { id: m.id(), at, baby: m.baby, angry: m.aggressive }),
                MobKind::Other(PIGLIN_BRUTE) => s.brutes.push(at),
                MobKind::Other(HOGLIN | ZOGLIN) => s.hoglins.push(at),
                _ => {}
            }
        }
        s
    }
    fn approach(&mut self, at: Cell) -> Res<()> {
        let h = &mut self.0.hands;
        let r = h.walk_to_goal(&|_, c| (2.0..=TOSS_RANGE).contains(&gap(c, at)));
        match sorted(h, r)? {
            true => Ok(()),
            false => soft("no way to the piglin"),
        }
    }
    fn toss_toward(&mut self, item: &str, at: Cell) -> Res<()> {
        let h = &mut self.0.hands;
        let p = cell_feet(at);
        let r = h.look(Vec3::new(p.x, p.y + 1.0, p.z));
        sorted(h, r)?;
        match Body::toss(h, item, 1)? {
            0 => soft("nothing to throw"),
            _ => Ok(()),
        }
    }
    fn retreat(&mut self, from: Cell) -> Res<()> {
        let h = &mut self.0.hands;
        let r = h.walk_to_goal(&|_, c| gap(c, from) >= 28.0);
        sorted(h, r).map(drop)
    }
    fn place(&mut self, item: &str, at: Cell) -> Res<()> {
        let h = &mut self.0.hands;
        let r = h.place_block(item, BlockPos::new(at.0, at.1, at.2));
        sorted(h, r)
    }
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()> { Body::collect(&mut self.0.hands, items, radius) }
    fn rest(&mut self, millis: u64) -> Res<()> {
        let r = Body::rest(&mut self.0.hands, millis);
        self.0.sense();
        r
    }
}
