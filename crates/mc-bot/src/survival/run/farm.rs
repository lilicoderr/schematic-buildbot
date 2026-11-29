//! Keeping food coming without hunting it down: breeding the animals that stay (two of each
//! species are never hunted) and a small crop field near water that is harvested when ripe and
//! sown again. The chores run between tasks and cost nothing when there is nothing to do.

use super::body::{Animal, Body, Fail, Res};
use super::ctx::Run;
use super::hunt::adults;
use super::junk::READY;
use crate::nav::Cell;
use crate::survival::plan::Inventory;
use crate::world::BlockPos;
use std::time::{Duration, Instant};

/// Seconds between two runs of the chores.
const EVERY: Duration = Duration::from_secs(20);
/// Animals may breed again after five minutes; a little more is waited.
const BREED_PAUSE: Duration = Duration::from_secs(330);
/// No more than this many adults of a species are bred up to.
const HERD: usize = 6;
/// Cooked food carried from which on breeding is not needed.
const STOCKED: u32 = 6;
const SEARCH: f64 = 40.0;
/// How far from the field centre crops are looked for and ground is tilled.
const FIELD: i32 = 7;
/// Plots in a field.
const PLOTS: usize = 16;
/// Water this close (blocks, same level or one above) keeps farmland wet.
const WATER: i32 = 4;
/// Actions per call, so the chores never hold up the tasks.
const BUDGET: u32 = 12;

/// `(seed item, crop block, age at which it is ripe)`.
pub const CROPS: [(&str, &str, u8); 4] =
    [("wheat_seeds", "wheat", 7), ("carrot", "carrots", 7), ("potato", "potatoes", 7), ("beetroot_seeds", "beetroots", 3)];

/// What to sow with what is carried: seeds freely, carrots and potatoes only beyond the two kept
/// to eat. The one there is most of.
pub fn seed_to_sow(inv: &Inventory) -> Option<&'static str> {
    let have = |s: &str| inv.items.get(s).copied().unwrap_or(0);
    CROPS
        .iter()
        .map(|c| c.0)
        .filter(|s| have(s) > if s.ends_with("seeds") { 0 } else { 2 })
        .max_by_key(|s| have(s))
}

/// The ripe age of a crop block, if it is one.
pub fn crop_of(block: &str) -> Option<(&'static str, u8)> {
    CROPS.iter().find(|c| c.1 == block).map(|c| (c.0, c.2))
}

/// Whether farmland at `p` stays wet: water within [`WATER`] blocks on its level or just above.
fn watered(view: &dyn Fn(BlockPos) -> Option<&'static str>, p: BlockPos) -> bool {
    (-WATER..=WATER).any(|dx| (-WATER..=WATER).any(|dz| (0..=1).any(|dy| view(BlockPos::new(p.x + dx, p.y + dy, p.z + dz)) == Some("water"))))
}

/// Ground a hoe can turn into watered farmland within [`FIELD`] of `centre`, nearest first.
pub fn tillable(view: &dyn Fn(BlockPos) -> Option<&'static str>, centre: Cell) -> Vec<BlockPos> {
    let mut found: Vec<BlockPos> = Vec::new();
    for dx in -FIELD..=FIELD {
        for dz in -FIELD..=FIELD {
            for dy in -1..=1 {
                let p = BlockPos::new(centre.0 + dx, centre.1 + dy - 1, centre.2 + dz);
                let top = BlockPos::new(p.x, p.y + 1, p.z);
                let soil = matches!(view(p), Some("dirt" | "grass_block"));
                if soil && view(top) == Some("air") && watered(view, p) {
                    found.push(p);
                }
            }
        }
    }
    found.sort_by_key(|p| ((p.x - centre.0).pow(2) + (p.z - centre.2).pow(2), p.y, p.x, p.z));
    found
}

/// Two animals to breed and the food to offer: the nearest two adults of a species that is
/// below [`HERD`] and whose food is carried twice.
pub fn breed_pair(animals: &[Animal], inv: &Inventory) -> Option<(i32, i32, &'static str)> {
    let have = |s: &str| inv.items.get(s).copied().unwrap_or(0);
    for a in animals.iter().filter(|a| !a.baby && !a.named) {
        let food = match a.species {
            "cow" | "sheep" => "wheat",
            "pig" | "rabbit" => "carrot",
            "chicken" => "wheat_seeds",
            _ => continue,
        };
        let n = adults(animals, a.species);
        if have(food) < 2 || !(2..HERD).contains(&n) {
            continue;
        }
        let mate = animals.iter().find(|b| b.id != a.id && b.species == a.species && !b.baby && !b.named)?;
        return Some((a.id, mate.id, food));
    }
    None
}

impl<B: Body> Run<B> {
    /// Breeding and crops, now and then, when the plan has nothing urgent to say about them.
    pub(super) fn food_chores(&mut self) -> Res<()> {
        if self.chores_at.is_some_and(|t| t.elapsed() < EVERY) {
            return Ok(());
        }
        self.chores_at = Some(Instant::now());
        let soft = |r: Res<()>| match r {
            Err(Fail::Soft(_)) => Ok(()),
            other => other,
        };
        soft(self.breed_round())?;
        soft(self.farm_round())
    }

    fn cooked_stock(&self) -> u32 {
        let inv = self.body.carried();
        READY.iter().map(|n| inv.items.get(*n).copied().unwrap_or(0)).sum()
    }

    fn breed_round(&mut self) -> Res<()> {
        if self.bred_at.is_some_and(|t| t.elapsed() < BREED_PAUSE) || self.cooked_stock() >= STOCKED {
            return Ok(());
        }
        let animals = self.body.animals(SEARCH);
        let Some((a, b, food)) = breed_pair(&animals, &self.body.carried()) else { return Ok(()) };
        for id in [a, b] {
            let Some(at) = self.body.animals(SEARCH).iter().find(|x| x.id == id).map(|x| x.at) else { return Ok(()) };
            self.approach(at)?;
            self.body.feed(id, food)?;
        }
        self.say(format!("fed two animals with {food}"));
        self.bred_at = Some(Instant::now());
        Ok(())
    }

    fn farm_round(&mut self) -> Res<()> {
        let inv = self.body.carried();
        let hoe = inv.tools.iter().map(|t| t.0.clone()).find(|t| t.ends_with("_hoe"));
        if self.farm.is_none() && (seed_to_sow(&inv).is_none() || hoe.is_none()) {
            return Ok(());
        }
        let centre = *self.farm.get_or_insert_with(|| self.body.feet());
        let mut budget = BUDGET;
        let mut field: Vec<(BlockPos, &'static str)> = Vec::new();
        let mut plots: Vec<BlockPos> = Vec::new();
        for dx in -FIELD..=FIELD {
            for dz in -FIELD..=FIELD {
                for dy in -2..=2 {
                    let p = BlockPos::new(centre.0 + dx, centre.1 + dy, centre.2 + dz);
                    match self.body.block(p) {
                        Some("farmland") if self.body.block(BlockPos::new(p.x, p.y + 1, p.z)) == Some("air") => plots.push(p),
                        Some(b) if crop_of(b).is_some() => field.push((p, b)),
                        _ => {}
                    }
                }
            }
        }
        // harvest what is ripe, and sow the plot again
        for (p, block) in field {
            let Some((_, ripe)) = crop_of(block) else { continue };
            if budget == 0 || self.body.crop_age(p).is_none_or(|age| age < ripe) {
                continue;
            }
            budget -= 1;
            self.go_to_block(p)?;
            self.body.dig(p)?;
            self.body.collect(&[], 6.0).or_else(soft_ok)?;
            plots.push(p.below());
        }
        // sow bare farmland, then till more ground while the field is small
        if let Some(hoe) = hoe {
            if plots.len() < PLOTS {
                let view_body = &self.body;
                let ground = tillable(&|p| view_body.block(p), centre);
                for p in ground.into_iter().take(PLOTS - plots.len()).take(3) {
                    if budget == 0 {
                        break;
                    }
                    budget -= 1;
                    self.go_to_block(p)?;
                    if self.body.use_on(&hoe, p).is_ok() {
                        plots.push(p);
                    }
                }
            }
        }
        for p in plots {
            let Some(seed) = seed_to_sow(&self.body.carried()) else { break };
            if budget == 0 {
                break;
            }
            budget -= 1;
            self.go_to_block(p)?;
            if self.body.use_on(seed, p).is_ok() && self.body.count("bone_meal") > 0 {
                let crop = BlockPos::new(p.x, p.y + 1, p.z);
                let _ = self.body.use_on("bone_meal", crop);
            }
        }
        Ok(())
    }
}

fn soft_ok(e: Fail) -> Res<()> {
    match e {
        Fail::Soft(_) => Ok(()),
        other => Err(other),
    }
}
