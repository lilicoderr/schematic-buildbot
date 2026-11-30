//! `care` applied to the loop: healing in a sealed niche, the way up to the surface, the sweep
//! of the drop cloud after a death.

use super::body::{soft, Body, Fail, Res};
use super::care::{is_hurt, stair_up, sweep_cells, FIT_FOOD};
use super::ctx::Run;
use super::ground::{carries, liquid, passable};
use crate::nav::Cell;
use crate::world::BlockPos;

const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// Rests of two seconds before the bot goes on hurt anyway.
const HEAL_ROUNDS: u32 = 90;
const STAIR_STEPS: u32 = 80;
/// Pickup range once standing in a cell of the sweep.
const SWEEP_PICKUP: f64 = 2.0;
const SWEEP_STOPS: usize = 70;

pub(super) fn held(inv: &crate::survival::plan::Inventory) -> u32 {
    inv.items.values().sum::<u32>() + inv.tools.len() as u32
}

impl<B: Body> Run<B> {
    /// Eat until the bar is full enough for regeneration; `false` when the food ran out first.
    pub(super) fn eat_up(&mut self) -> Res<bool> {
        for _ in 0..10 {
            if self.body.food() >= FIT_FOOD {
                return Ok(true);
            }
            match self.body.eat() {
                Ok(()) => {}
                Err(Fail::Soft(_)) => return Ok(false),
                Err(e) => return Err(e),
            }
        }
        Ok(self.body.food() >= FIT_FOOD)
    }

    /// Close the sides of the cell the bot stands in (a 1x2 niche) and light it.
    pub(super) fn seal_niche(&mut self) -> Res<()> {
        let feet = self.body.feet();
        if self.niche == Some(feet) {
            return Ok(());
        }
        for (dx, dz) in SIDES {
            for _ in 0..2 {
                let open = (0..2).any(|dy| self.body.block(BlockPos::new(feet.0 + dx, feet.1 + dy, feet.2 + dz)).is_some_and(|n| passable(n) && !liquid(n)));
                if !open {
                    break;
                }
                match self.body.wall_off((feet.0 + dx, feet.1, feet.2 + dz)) {
                    Ok(()) => {}
                    Err(Fail::Soft(_)) => break,
                    Err(e) => return Err(e),
                }
            }
        }
        if self.underground() && self.body.count("torch") > 0 {
            if let Ok(p) = self.body.place_nearby("torch") {
                self.state.placed.insert((p.x, p.y, p.z));
            }
        }
        self.niche = Some(feet);
        Ok(())
    }

    /// Between rounds: below 12 health stop risky work, eat, seal a niche and rest until 16
    /// health and 18 food. Without food nothing is waited for: hunting is the top task then
    /// (see `food_first`), and the risky parts of the work stay gated by `hurt`.
    pub(super) fn mind_health(&mut self) -> Res<()> {
        let was = self.hurt;
        self.hurt = is_hurt(was, self.body.health(), self.body.food());
        if !self.hurt {
            if was {
                self.say("healed: back to work");
            }
            return Ok(());
        }
        if !was {
            self.say(format!("hurt ({} health, {} food): no risky work until healed", self.body.health(), self.body.food()));
        }
        if !self.eat_up()? {
            return Ok(());
        }
        self.seal_niche()?;
        for _ in 0..HEAL_ROUNDS {
            self.upkeep()?;
            self.hurt = is_hurt(true, self.body.health(), self.body.food());
            if !self.hurt {
                self.say("healed: back to work");
                return Ok(());
            }
            if !self.eat_up()? {
                return Ok(());
            }
            self.body.rest(2000)?;
        }
        Ok(())
    }

    /// Up to the open sky: the remembered way out, else a 45 degree staircase (never under
    /// falling blocks, never beside liquid).
    pub(super) fn surface_first(&mut self) -> Res<()> {
        let mut turns = 0;
        for _ in 0..STAIR_STEPS {
            if !self.underground() {
                return Ok(());
            }
            self.upkeep()?;
            if let Some(exit) = self.surface.filter(|e| *e != self.body.feet()) {
                let near = move |c: Cell| ((c.0 - exit.0).abs() + (c.1 - exit.1).abs() + (c.2 - exit.2).abs()) as u32 * 10;
                if self.go(&|_, c| c == exit, &near).is_ok() {
                    continue;
                }
                self.surface = None;
            }
            let (x, y, z) = self.body.feet();
            let way = SIDES.iter().find_map(|&d| {
                let body = &self.body;
                stair_up(&|p| body.block(p), (x, y, z), d).map(|dig| (d, dig))
            });
            let Some((d, dig)) = way else {
                turns += 1;
                if turns > 2 {
                    return soft("no safe way up to the surface");
                }
                self.body.rest(300)?;
                continue;
            };
            for p in dig {
                self.body.dig(p)?;
            }
            self.body.step((x + d.0, y + 1, z + d.1))?;
        }
        soft("the way up took too long")
    }

    /// The cells worth standing in to pick up a drop cloud around `at`: ground to stand on and
    /// room for the body, none within a block of one already taken.
    fn sweep_stops(&self, at: Cell) -> Vec<Cell> {
        let mut stops: Vec<Cell> = Vec::new();
        for c in sweep_cells(at, 4) {
            let b = |dy: i32| self.body.block(BlockPos::new(c.0, c.1 + dy, c.2));
            let room = b(0).is_some_and(|n| passable(n) && !liquid(n)) && b(1).is_some_and(|n| passable(n) && !liquid(n));
            let floor = b(-1).is_some_and(carries);
            let covered = stops.iter().any(|s| (s.0 - c.0).abs().max((s.2 - c.2).abs()) <= 1 && s.1 == c.1);
            if room && floor && !covered {
                stops.push(c);
            }
        }
        stops.truncate(SWEEP_STOPS);
        stops
    }

    /// Walk through the drop cloud (radius 4, two below to one above the death place) picking up;
    /// returns how many items were gained. Stops once `want` items are in (0: do the whole sweep).
    pub(super) fn sweep_drops(&mut self, at: Cell, want: u32, late: &dyn Fn() -> bool) -> Res<u32> {
        let start = held(&self.body.carried());
        let gained = |s: &Self| held(&s.body.carried()).saturating_sub(start);
        for stop in self.sweep_stops(at) {
            if late() || (want > 0 && gained(self) >= want) {
                break;
            }
            let near = move |c: Cell| ((c.0 - stop.0).abs() + (c.1 - stop.1).abs() + (c.2 - stop.2).abs()) as u32 * 10;
            match self.go(&|_, c| c == stop, &near) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
            match self.body.collect(&[], SWEEP_PICKUP) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(gained(self))
    }
}
