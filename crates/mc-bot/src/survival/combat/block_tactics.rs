//! Blocks as tactics: a wall against arrows, hiding before healing, and taking the bot's own
//! blocks down again afterwards. The decisions are pure (they only read the [`View`]); the
//! live placing goes through the ordinary [`Hands::place_block`], so reach, face and the
//! server's own timing stay vanilla.

use super::fighter::Fighter;
use super::kit;
use crate::survival::act::error::Result;
use crate::world::BlockPos;

/// Blocks one fight may place for walls, and the most the bot takes down afterwards.
pub const MAX_TACTICAL_BLOCKS: usize = 4;

impl Fighter {
    /// Place one block into `at` (chosen by the decision) and remember it as the bot's own.
    pub fn place_tactical(&mut self, at: BlockPos) -> Result<()> {
        self.lower_shield()?;
        let Some(item) = kit::FILLERS.iter().copied().find(|f| self.hands.count_of(f) > 0) else {
            return self.hands.idle(std::time::Duration::from_millis(50));
        };
        match self.hands.place_block_within(item, at, super::kit::PLACE_WAIT) {
            Ok(()) => {
                self.place_fails = 0;
                if self.wall_blocks.len() < 32 {
                    self.wall_blocks.push(at);
                }
            }
            Err(e) => {
                self.hands.alive()?;
                self.placing_failed();
                if self.trace {
                    eprintln!("tactical block: {e}");
                }
            }
        }
        if let Some(weapon) = super::supply_live::sturdy_weapon(&self.hands) {
            self.hands.equip(weapon)?;
        }
        self.since_swing = 0;
        self.body = super::body::Body::at(self.hands.client.feet);
        Ok(())
    }

    /// After a won fight: break the blocks this module placed and nothing else. Returns how many.
    pub fn clean_up_blocks(&mut self) -> Result<u32> {
        let mine: Vec<BlockPos> = std::mem::take(&mut self.wall_blocks);
        let mut broken = 0;
        for at in mine.into_iter().take(MAX_TACTICAL_BLOCKS * 4) {
            self.hands.apply();
            // only a block that is still one of the filler blocks (it may have been replaced)
            let ours = self.hands.block_name(at).is_some_and(|n| kit::FILLERS.contains(&n));
            if ours && self.hands.placed.contains(&at) && self.hands.mine(at).is_ok() {
                broken += 1;
            }
        }
        if let Some(weapon) = super::supply_live::sturdy_weapon(&self.hands) {
            self.hands.equip(weapon)?;
        }
        self.since_swing = 0;
        self.body = super::body::Body::at(self.hands.client.feet);
        Ok(broken)
    }
}

impl Fighter {
    /// Break one of the bot's own blocks (a shelter door), nothing else.
    pub fn open_tactical(&mut self, at: BlockPos) -> Result<()> {
        self.lower_shield()?;
        self.hands.apply();
        let ours = self.hands.block_name(at).is_some_and(|n| kit::FILLERS.contains(&n)) && self.hands.placed.contains(&at);
        if ours {
            if let Err(e) = self.hands.dig_block(at) {
                self.hands.alive()?;
                if self.trace {
                    eprintln!("open door: {e}");
                }
            }
        } else {
            self.hands.idle(std::time::Duration::from_millis(50))?;
        }
        if let Some(weapon) = super::supply_live::sturdy_weapon(&self.hands) {
            self.hands.equip(weapon)?;
        }
        self.since_swing = 0;
        self.body = super::body::Body::at(self.hands.client.feet);
        Ok(())
    }
}

use super::deadend::is_dead_end;
use super::escape::{dark, passable};
use super::field::{ledge, Flood};
use super::mobs::{Hostile, MobKind};
use super::survive::{archers_on, needs_food, safe_to_eat};
use super::threat::{estimate, Verdict};
use super::view::{Decision, Memory, View, Why};
use crate::nav::{cell_feet, feet_cell};
use crate::world::Vec3;

/// How far (in steps) the bot looks for somewhere to hide and eat.
const HIDE_STEPS: u32 = 18;
/// Blocks of wall per fight.
const WALL_BUDGET: u32 = 4;

/// Heal safely: eat where no archer can see or reach the bot, walking there first (along a
/// route that is no dead end), and put up a wall when there is no such place.
pub fn heal(v: &View, mem: &mut Memory) -> Option<Decision> {
    if !needs_food(v) {
        return None;
    }
    if safe_to_eat(v, v.feet) {
        return Some(Decision::Eat);
    }
    let busy = |m: &Hostile| match m.kind() {
        MobKind::Creeper => m.swelling,
        MobKind::Skeleton => false,
        _ => v.feet.dist(m.pos) < MELEE_FIRST,
    };
    if v.mobs.iter().any(busy) {
        return None;
    }
    let from = feet_cell(v.feet);
    let flood = Flood::run(v.grid, from, HIDE_STEPS, &|c| passable(from, c, v.mobs) && !dark(v.grid, from, c));
    let spot = flood.order.iter().copied().filter(|&c| c != from).find(|&c| safe_to_eat(v, cell_feet(c)) && !ledge(v.grid, c) && !is_dead_end(v.grid, c));
    if let Some(c) = spot {
        return Some(Decision::Move { path: flood.path(c), face: None, sprint: true, why: Why::Cover });
    }
    wall_up(v, mem)
}

/// The cell where a ray from the bot toward `from` first leaves the bot's own column, at foot
/// height (`head` false) or one higher.
fn wall_cell(feet: Vec3, from: Vec3, head: bool) -> BlockPos {
    let (dx, dz) = (from.x - feet.x, from.z - feet.z);
    let len = dx.hypot(dz).max(1e-9);
    let (x, z) = (feet.x + dx / len * 1.0, feet.z + dz / len * 1.0);
    BlockPos::new(x.floor() as i32, feet.y.floor() as i32 + i32::from(head), z.floor() as i32)
}

/// One block of a wall between the bot and the archer that has it in sight: first the cell at
/// foot height, then the one above (the eye line). Never with a melee mob at the bot.
pub fn wall_up(v: &View, mem: &mut Memory) -> Option<Decision> {
    if !super::supply::may_place(v, 1) || mem.placed_count >= WALL_BUDGET || v.mobs.iter().any(|m| m.kind() != MobKind::Skeleton && v.feet.dist(m.pos) < 3.5) {
        return None;
    }
    let archer = *archers_on(v, v.feet).first()?;
    let here = wall_cell(v.feet, archer.pos, false);
    let above = wall_cell(v.feet, archer.pos, true);
    let free = |p: BlockPos| v.grid.kind(p) == super::grid::Kind::Air;
    let held = |p: BlockPos| v.grid.kind(p.below()).is_solid();
    if in_body(v.feet, here) || in_body(v.feet, above) {
        return None;
    }
    let at = if free(here) && held(here) {
        here
    } else if free(above) && !free(here) {
        above
    } else {
        return None;
    };
    mem.placed_count += 1;
    Some(Decision::Place { at })
}

/// In a fight: a wounded bot under archer fire puts up a wall.
pub fn fire_cover(v: &View, mem: &mut Memory) -> Option<Decision> {
    if v.me.health < 12.0 {
        return wall_up(v, mem);
    }
    None
}

/// Whether the standing bot's body overlaps the cell `p` (a block cannot be placed there).
pub fn in_body(feet: Vec3, p: BlockPos) -> bool {
    let over = |v: f64, c: i32| v + 0.3 > f64::from(c) && v - 0.3 < f64::from(c) + 1.0;
    over(feet.x, p.x) && over(feet.z, p.z) && feet.y + 1.8 > f64::from(p.y) && feet.y < f64::from(p.y) + 1.0
}

/// Blocks of a funnel: both sides and the back of the cell, so that melee mobs come one lane.
const FUNNEL_BLOCKS: u32 = 3;

/// Outnumbered by zombies that are still on their way: close the two sides and the back at foot
/// height (zombies cannot climb a block), which leaves one lane to the front.
pub fn funnel(v: &View, mem: &mut Memory) -> Option<Decision> {
    let from = feet_cell(v.feet);
    if v.blocks < 3 || v.me.health < 10.0 || estimate(v.me, v.mobs, v.feet) != Verdict::Careful || mem.funnel.is_some_and(|c| c != from) || mem.placed_count > FUNNEL_BLOCKS {
        return None;
    }
    let zombies: Vec<&Hostile> = v.mobs.iter().filter(|m| m.kind() == MobKind::Zombie && v.feet.dist(m.pos) < 14.0).collect();
    let others = v.mobs.iter().any(|m| m.kind() != MobKind::Zombie && v.feet.dist(m.pos) < 16.0);
    if others || zombies.len() < 3 || zombies.iter().any(|m| v.feet.dist(m.pos) < 4.5) {
        return None;
    }
    let n = zombies.len() as f64;
    let (dx, dz) = (zombies.iter().map(|m| m.pos.x).sum::<f64>() / n - v.feet.x, zombies.iter().map(|m| m.pos.z).sum::<f64>() / n - v.feet.z);
    // a ring is no funnel case: every zombie must come from the same quarter
    let len = dx.hypot(dz).max(1e-9);
    if zombies.iter().any(|m| ((m.pos.x - v.feet.x) * dx + (m.pos.z - v.feet.z) * dz) / (len * v.feet.horiz_dist(m.pos).max(1e-9)) < 0.5) {
        return None;
    }
    let (front, side) = if dx.abs() >= dz.abs() { ((dx.signum() as i32, 0), (0, 1)) } else { ((0, dz.signum() as i32), (1, 0)) };
    let cells = [(side.0, side.1), (-side.0, -side.1), (-front.0, -front.1)];
    let at = cells.iter().map(|d| BlockPos::new(from.0 + d.0, from.1, from.2 + d.1)).find(|p| {
        v.grid.kind(*p) == super::grid::Kind::Air && v.grid.kind(p.below()).is_solid() && !in_body(v.feet, *p) && v.mobs.iter().all(|m| m.pos.horiz_dist(Vec3::new(f64::from(p.x) + 0.5, m.pos.y, f64::from(p.z) + 0.5)) > 1.5)
    })?;
    mem.funnel = Some(from);
    mem.placed_count += 1;
    Some(Decision::Place { at })
}

/// A meal in progress: go on while nothing threatens, let go of the food (nothing is consumed)
/// when a melee mob comes within reach, a creeper starts its fuse or comes close, or an archer
/// gets sight of the bot. The next decision then fights, retreats or raises the shield.
const MELEE_FIRST: f64 = 10.0;

pub fn meal(v: &View) -> Decision {
    let shut = super::shelter::enclosed(v.grid, feet_cell(v.feet));
    let danger = v.mobs.iter().any(|m| match m.kind() {
        MobKind::Creeper => m.swelling || (!shut && v.feet.dist(m.pos) < super::mobs::SWELL_CANCEL),
        MobKind::Skeleton => false,
        // behind walls (a shelter) melee mobs cannot reach the bot
        k => !shut && v.feet.dist(m.pos) < 4.0 + k.speed() * 1.8,
    }) || !archers_on(v, v.feet).is_empty();
    if danger {
        Decision::StopEat
    } else {
        Decision::Eat
    }
}

/// A tick longer than a meal can last: the server has surely finished or dropped it.
const MEAL_TICKS: i32 = 40;

impl Fighter {
    /// One tick of eating: start the meal, or go on with it; it ends when the food is consumed.
    pub fn eat_tick(&mut self) -> Result<()> {
        self.lower_shield()?;
        self.sprint(false)?;
        if self.eating == 0 {
            match self.hands.begin_eating() {
                Ok(Some(item)) => (self.eat_item, self.eating) = (Some(item), 1),
                Ok(None) => {}
                Err(e) => {
                    self.hands.alive()?;
                    eprintln!("could not eat: {e}");
                }
            }
        } else {
            self.eating += 1;
            self.hands.apply();
            let eaten = self.eat_item.is_some_and(|(food, before)| self.hands.count_of(food) < before);
            if eaten || self.eating > MEAL_TICKS {
                self.finish_meal()?;
            }
        }
        self.advance(&mut Vec::new(), 0.0)
    }

    /// Let go of the food before it is finished: nothing is consumed.
    pub fn stop_eating(&mut self) -> Result<()> {
        self.hands.release_use()?;
        self.finish_meal()?;
        self.advance(&mut Vec::new(), 0.0)
    }

    fn finish_meal(&mut self) -> Result<()> {
        (self.eating, self.eat_item) = (0, None);
        if let Some(weapon) = super::supply_live::sturdy_weapon(&self.hands) {
            self.hands.equip(weapon)?;
        }
        self.since_swing = 0;
        Ok(())
    }
}
