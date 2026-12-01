//! Hunting for drops: the nearest passive animal that is fair game, a walk to it that stays off
//! water, lava and cliffs, hits with the best weapon, and the drops picked up. Two of each
//! species stay alive (they breed again, see `farm`). Monsters are only waited for, at night, when
//! the run was allowed to: the combat guard does the killing.

use super::body::{soft, Animal, Body, Fail, Res};
use super::ctx::{Progress, Run};
use super::early_order::{WOOL, WOOL_FOR_BED};
use super::explore::Explorer;
use super::gather::DROPS;
use super::ground::{carries, liquid, passable};
use super::junk::READY;
use crate::nav::Cell;
use crate::survival::plan::hunt::PREY;
use crate::world::BlockPos;
use std::collections::BTreeMap;

/// Animals of a species left alive near the bot (breeding stock).
pub const KEEP: usize = 2;
const SEARCH: f64 = 40.0;
/// Horizontal distance (blocks, between cell centers) the bot closes in to before it swings:
/// the real reach is 3.0 from the eye to the hitbox, and the animal keeps wandering.
pub const CLOSE: f64 = 2.5;
/// Failed attempts on one animal before it is left alone.
const GIVE_UP_ON: u32 = 3;
/// Distance a herd mate counts from, and what each one is worth against distance (blocks).
const HERD_RADIUS: f64 = 6.0;
const HERD_PULL: f64 = 0.25;
const SWINGS: u32 = 16;
/// Rounds without an animal in sight before the task gives up.
const PATIENCE: u32 = 14;
const MAX_ROUNDS: u32 = 300;

/// Straight-line distance between two cells.
fn gap(a: Cell, b: Cell) -> f64 {
    let d = |p: i32, q: i32| f64::from(p - q).powi(2);
    (d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)).sqrt()
}

pub fn adults(animals: &[Animal], species: &str) -> usize {
    animals.iter().filter(|a| a.species == species && !a.baby).count()
}

/// The prey to go after: of `species`, grown, unnamed (a named animal is somebody's), white if
/// white wool is the aim, standing somewhere `safe`, and only while more than `keep` adults of
/// its species are about. The nearest one.
pub fn choose<'a>(
    animals: &'a [Animal],
    feet: Cell,
    species: &[&str],
    white_only: bool,
    keep: usize,
    safe: &dyn Fn(Cell) -> bool,
) -> Option<&'a Animal> {
    animals
        .iter()
        .filter(|a| species.contains(&a.species) && !a.baby && !a.named && (!white_only || a.white))
        .filter(|a| adults(animals, a.species) > keep && safe(a.at))
        .min_by(|a, b| score(animals, feet, a).total_cmp(&score(animals, feet, b)).then(a.id.cmp(&b.id)))
}

/// Distance to an animal, a little shorter for each herd mate near it (herds feed several hits).
fn score(animals: &[Animal], feet: Cell, a: &Animal) -> f64 {
    let mates = animals.iter().filter(|o| o.id != a.id && o.species == a.species && gap(o.at, a.at) <= HERD_RADIUS).count().min(3);
    gap(feet, a.at) - HERD_PULL * mates as f64
}

pub fn near_enough(from: Cell, at: Cell) -> bool {
    let d = |p: i32, q: i32| f64::from(p - q).powi(2);
    (from.1 - at.1).abs() <= 1 && (d(from.0, at.0) + d(from.2, at.2)).sqrt() <= CLOSE
}

/// Whether an animal at `c` may be walked up to: ground under it, no liquid around, and no drop
/// of more than three blocks next to it.
pub fn safe_spot(view: &dyn Fn(BlockPos) -> Option<&'static str>, c: Cell) -> bool {
    let at = |dx: i32, dy: i32, dz: i32| view(BlockPos::new(c.0 + dx, c.1 + dy, c.2 + dz));
    if !at(0, -1, 0).is_some_and(carries) || !(0..2).all(|dy| at(0, dy, 0).is_some_and(|n| passable(n) && !liquid(n))) {
        return false;
    }
    let wet = (-2..=2).any(|dx| (-2..=2).any(|dz| (-1..=1).any(|dy| at(dx, dy, dz).is_some_and(liquid))));
    let ledge = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| !(1..=3).any(|d| at(dx, -d, dz).is_some_and(carries)));
    !wet && !ledge
}

/// The items the given mobs drop (what to pick up after a kill).
pub fn drops_of(mobs: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> =
        PREY.iter().filter(|p| mobs.iter().any(|m| m == p.mob)).flat_map(|p| p.drops.iter().map(|d| d.0)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The cooked item a species ends up as, for the hunger rule.
fn cooked_of(species: &str) -> Option<&'static str> {
    Some(match species {
        "cow" => "cooked_beef",
        "pig" => "cooked_porkchop",
        "sheep" => "cooked_mutton",
        "chicken" => "cooked_chicken",
        "rabbit" => "cooked_rabbit",
        _ => return None,
    })
}

impl<B: Body> Run<B> {
    fn safe_prey_spot(&self, c: Cell) -> bool {
        let body = &self.body;
        safe_spot(&|p| body.block(p), c)
    }

    /// Hungry with nothing to eat and game in sight: hunt before anything else (the plan is
    /// just that meal, cooked). `None`: carry on with the real plan.
    pub(super) fn food_first(&self) -> Option<BTreeMap<String, u32>> {
        // hurt and not fed enough to regenerate: food is the top task
        let starving = self.body.food() <= 12 || (self.hurt && self.body.food() < super::care::FIT_FOOD);
        if !starving {
            return None;
        }
        let inv = self.body.carried();
        let held = |names: &[&str]| names.iter().any(|n| inv.items.get(*n).is_some_and(|c| *c > 0));
        if held(&READY) || held(&["beef", "porkchop", "mutton", "chicken", "rabbit"]) {
            return None;
        }
        self.prey_meal(4)
    }

    /// `count` more cooked meals of the nearest fair game in sight (on top of what is held).
    pub(super) fn prey_meal(&self, count: u32) -> Option<BTreeMap<String, u32>> {
        let animals = self.body.animals(SEARCH);
        let feet = self.body.feet();
        let game = ["cow", "pig", "sheep", "chicken", "rabbit"];
        let prey = choose(&animals, feet, &game, false, KEEP, &|c| self.safe_prey_spot(c))?;
        let cooked = cooked_of(prey.species)?;
        Some(BTreeMap::from([(cooked.to_string(), self.body.count(cooked) + count)]))
    }

    /// Kill game until `count` more `item` are carried.
    pub(super) fn hunt_task(&mut self, item: &str, count: u32, mobs: &[String], hostile: bool, explorer: &mut Explorer) -> Res<()> {
        let drops = drops_of(mobs);
        let species: Vec<&str> = mobs.iter().map(String::as_str).collect();
        let total = self.body.count(item) + count;
        let (mut idle, mut misses) = (0, 0);
        let mut failed: BTreeMap<i32, u32> = BTreeMap::new();
        let mut watch = Progress::new(self.body.feet(), self.body.count(item));
        for _ in 0..MAX_ROUNDS {
            self.upkeep()?;
            if self.body.free_slots() <= 4 {
                return soft("inventory full");
            }
            match self.body.collect(&drops, DROPS) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
            if self.body.count(item) >= total {
                return Ok(());
            }
            if hostile {
                idle += 1;
                if idle > PATIENCE * 3 {
                    return soft(format!("no monster came by for {item}"));
                }
                self.wait_for_monsters(explorer)?;
                continue;
            }
            // a step or a change in the count is progress; none for the limit ends the hunt
            if self.stalled(&mut watch, self.body.feet(), self.body.count(item), &format!("hunt:{item}")) {
                return soft(format!("hunting {item}: no progress"));
            }
            let mut animals = self.body.animals(SEARCH);
            animals.retain(|a| failed.get(&a.id).is_none_or(|n| *n < GIVE_UP_ON));
            let target = choose(&animals, self.body.feet(), &species, item == "white_wool", KEEP, &|c| self.safe_prey_spot(c)).cloned();
            let Some(target) = target else {
                // the early food step never walks to find game: the step ends with what is in sight
                if self.hunt_in_sight {
                    return soft(format!("no animal in sight for the food step ({item})"));
                }
                idle += 1;
                if idle > PATIENCE {
                    return soft(format!("no {} left to hunt for {item}", species.join("/")));
                }
                match self.explore_surface(explorer) {
                    Ok(()) | Err(Fail::Soft(_)) => {}
                    Err(e) => return Err(e),
                }
                continue;
            };
            idle = 0;
            match self.chase(&target) {
                Ok(()) => misses = 0,
                Err(Fail::Soft(why)) => {
                    misses += 1;
                    *failed.entry(target.id).or_default() += 1;
                    self.say(format!("hunting {item}: {why}"));
                    if misses >= 6 {
                        return soft(format!("hunting {item}: {why}"));
                    }
                    self.body.rest(300)?;
                }
                Err(e) => return Err(e),
            }
        }
        soft(format!("hunting {item} took too many rounds"))
    }

    /// Kill unsheared sheep of any colour until one colour has [`WOOL_FOR_BED`] wool carried (the
    /// bed step of the early order). Babies, named and sheared sheep are left alone.
    pub(super) fn hunt_wool(&mut self, explorer: &mut Explorer) -> Res<()> {
        let mut pick: Vec<&str> = WOOL.to_vec();
        pick.push("mutton");
        let (mut idle, mut misses) = (0, 0);
        let mut failed: BTreeMap<i32, u32> = BTreeMap::new();
        for _ in 0..MAX_ROUNDS {
            self.upkeep()?;
            // between the legs of the hunt: dusk or hurt ends it, so the shelter comes first
            if self.body.day_time().is_some_and(|t| super::care::shelter_wanted(t, self.body.armor_points())) {
                return soft("dusk: the shelter comes first");
            }
            if self.body.health() < super::care::HURT_BELOW {
                return soft("hurt: healing comes first");
            }
            if self.body.free_slots() <= 4 {
                return soft("inventory full");
            }
            match self.body.collect(&pick, DROPS) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
            if WOOL.iter().any(|w| self.body.count(w) >= WOOL_FOR_BED) {
                return Ok(());
            }
            let mut animals = self.body.animals(SEARCH);
            animals.retain(|a| a.species == "sheep" && a.wool & 0x10 == 0 && failed.get(&a.id).is_none_or(|n| *n < GIVE_UP_ON));
            let target = choose(&animals, self.body.feet(), &["sheep"], false, KEEP, &|c| self.safe_prey_spot(c)).cloned();
            let Some(target) = target else {
                idle += 1;
                if idle > PATIENCE {
                    return soft("no sheep left to hunt for a bed");
                }
                match self.explore_surface(explorer) {
                    Ok(()) | Err(Fail::Soft(_)) => {}
                    Err(e) => return Err(e),
                }
                continue;
            };
            idle = 0;
            match self.chase(&target) {
                Ok(()) => misses = 0,
                Err(Fail::Soft(why)) => {
                    misses += 1;
                    *failed.entry(target.id).or_default() += 1;
                    self.say(format!("hunting wool: {why}"));
                    if misses >= 6 {
                        return soft(format!("hunting wool: {why}"));
                    }
                    self.body.rest(300)?;
                }
                Err(e) => return Err(e),
            }
        }
        soft("hunting wool took too many rounds")
    }

    /// Walk to where an animal at `at` can be hit or fed (it may wander off meanwhile; the
    /// caller looks again).
    pub(super) fn approach(&mut self, at: Cell) -> Res<()> {
        let close = |c: Cell| near_enough(c, at);
        if close(self.body.feet()) {
            return Ok(());
        }
        self.go(&|_, c| close(c), &|c| ((c.0 - at.0).abs() + (c.2 - at.2).abs()) as u32 * 10)
    }

    /// Walk up to the animal and hit it until it is gone (dead or out of sight).
    fn chase(&mut self, prey: &Animal) -> Res<()> {
        for _ in 0..SWINGS {
            let Some(now) = self.body.animals(SEARCH).into_iter().find(|a| a.id == prey.id) else { return Ok(()) };
            if !self.safe_prey_spot(now.at) {
                return soft("the animal went somewhere unsafe");
            }
            self.approach(now.at)?;
            self.upkeep()?;
            // swing only with the animal in reach and in sight; it may have wandered meanwhile
            let still = self.body.animals(SEARCH).into_iter().find(|a| a.id == prey.id);
            let Some(still) = still else { return Ok(()) };
            let (here, p) = (self.body.feet(), still.at);
            if !near_enough(here, p) || !self.body.can_reach(BlockPos::new(p.0, p.1, p.2)) {
                self.body.rest(100)?;
                continue;
            }
            self.body.attack(now.id)?;
        }
        soft("the animal got away")
    }

    /// Monsters come to the bot at night; the guard fights them and the drops are picked up.
    fn wait_for_monsters(&mut self, explorer: &mut Explorer) -> Res<()> {
        if !self.hunt_hostile || !self.body.is_night() {
            return soft("monsters are only hunted at night, when allowed");
        }
        if self.body.health() < 14.0 {
            return soft("too hurt to look for monsters");
        }
        if self.body.food() < 18 {
            // fed before the fight
            match self.body.eat() {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let feet = self.body.feet();
        if self.body.hostiles_near(feet, 24.0) == 0 {
            match self.explore_surface(explorer) {
                Ok(()) | Err(Fail::Soft(_)) => Ok(()),
                Err(e) => Err(e),
            }
        } else {
            self.body.rest(1000)
        }
    }
}
