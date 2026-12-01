//! The ender pearl stage on a real [`Run`]: choose bartering or hunting, then do it.
//! Hunting stands in cover (a roof two up, found or dug into a hillside), aggroes an enderman
//! on purpose and fights it there. **Not live-tested.**

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use crate::survival::nether::dimension::Dim;
use crate::survival::nether::search::seek_enders;
use super::endermen::{choose_source, hunt, is_cover, tunnel_plan, warped_clue, Ender, EnderBody, Options, Source, EYE, WATER_RADIUS};
use super::explore::Explorer;
use super::ground::{carries, liquid, passable};
use super::runner::Outcome;
use crate::nav::{cell_feet, Cell};
use crate::survival::nether::barter;
use crate::world::BlockPos;

fn name_at<B: Body>(b: &B, c: Cell) -> Option<&'static str> {
    b.block(BlockPos::new(c.0, c.1, c.2))
}

fn solid_at<B: Body>(b: &B, c: Cell) -> bool {
    name_at(b, c).is_some_and(|n| !passable(n))
}

fn water_at<B: Body>(b: &B, c: Cell) -> bool {
    name_at(b, c).is_some_and(liquid)
}

/// Not falling, not next to liquid: safe to tunnel through.
fn diggable_at<B: Body>(b: &B, c: Cell) -> bool {
    let falls = name_at(b, c).is_some_and(|n| n.contains("gravel") || n.contains("sand") || n.contains("concrete_powder"));
    let wet = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, 0, 1), (0, 0, -1)].iter().any(|d| water_at(b, (c.0 + d.0, c.1 + d.1, c.2 + d.2)));
    !falls && !wet
}

fn cover_here<B: Body>(b: &B, c: Cell) -> bool {
    is_cover(&|x| solid_at(b, x), &|x| water_at(b, x), c)
}

/// A spot to build cover on: room for the body on a floor that carries, and no liquid (lava
/// too) within the water radius, so the built cover passes [`is_cover`] and nothing hot or wet
/// is next to the bot.
fn dry_spot<B: Body>(b: &B, c: Cell) -> bool {
    let room = !solid_at(b, c) && !solid_at(b, (c.0, c.1 + 1, c.2));
    let floor = name_at(b, (c.0, c.1 - 1, c.2)).is_some_and(carries);
    let r = WATER_RADIUS;
    let wet = (-r..=r).any(|dx| (-r..=r).any(|dz| (-1..=1).any(|dy| water_at(b, (c.0 + dx, c.1 + dy, c.2 + dz)))));
    room && floor && !wet
}

/// Walls on at least three sides at foot level: a pit. Digging out of one breaks its own wall.
fn walled_here<B: Body>(b: &B, c: Cell) -> bool {
    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter(|(dx, dz)| solid_at(b, (c.0 + dx, c.1, c.2 + dz))).count() >= 3
}

fn tunnel_here<B: Body>(b: &B, c: Cell) -> Option<super::endermen::Tunnel> {
    tunnel_plan(&|x| solid_at(b, x), &|x| water_at(b, x), &|x| diggable_at(b, x), c)
}

/// How long one rest slice lasts between checks for trouble.
const REST_SLICE_MS: u64 = 1_000;

pub struct RunEnder<'a, B: Body> {
    pub run: &'a mut Run<B>,
    pub explorer: Explorer,
    /// The nearest warped nylium seen so far: where to head when none is in view any more.
    pub clue: Option<Cell>,
}

impl<B: Body> RunEnder<'_, B> {
    /// The Nether search: lava-aware travel toward a warped forest or along a spiral, with no
    /// day or night gating (the Nether has no day). Errors from the action layer are retries.
    fn explore_nether(&mut self) -> Res<()> {
        let Some(nb) = self.run.body.nether() else { return soft("this body cannot travel in the Nether") };
        match seek_enders(nb, &mut self.explorer.nether) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::Other => soft(e.to_string()),
            Err(e) => Err(Fail::Lost(e.to_string())),
        }
    }

    /// Cover that already exists: walk to it, or dig a tunnel into a hillside that ends in it.
    fn find_cover(&mut self) -> Res<bool> {
        let feet = self.run.body.feet();
        if cover_here(&self.run.body, feet) {
            return Ok(true);
        }
        // Leaving a walled pit: walk out through an open side only. The planner must not dig its
        // own walls, and a tunnel is no goal from inside one (it would be dug out of).
        let walled = walled_here(&self.run.body, feet);
        let goal = |b: &B, c: Cell| cover_here(b, c) || (!walled && tunnel_here(b, c).is_some());
        self.run.walk_only = walled;
        let walked = self.run.go(&goal, &|_| 0);
        self.run.walk_only = false;
        match walked {
            Ok(()) => {}
            // no way out (a sealed pit, say): no cover, and the hunt decides what that means
            Err(Fail::Soft(_)) => return Ok(false),
            Err(e) => return Err(e),
        }
        let feet = self.run.body.feet();
        if cover_here(&self.run.body, feet) {
            return Ok(true);
        }
        if walled_here(&self.run.body, feet) {
            return Ok(false);
        }
        let Some(plan) = tunnel_here(&self.run.body, feet) else { return Ok(false) };
        for step in &plan.steps {
            for c in plan.dig.iter().filter(|c| c.0 == step.0 && c.2 == step.2) {
                self.run.body.dig(BlockPos::new(c.0, c.1, c.2))?;
            }
            self.run.body.step(*step)?;
        }
        Ok(cover_here(&self.run.body, self.run.body.feet()))
    }

    /// No cover to be had: build a one-cell hut (walls, roof, one open side for a lookout) on
    /// the spot. A spot with liquid about is left for a dry one first, a walled pit is never dug
    /// out of, and other mobs are fought before the building starts.
    fn build_cover(&mut self) -> Res<bool> {
        let start = self.run.body.feet();
        if !dry_spot(&self.run.body, start) {
            self.run.walk_only = true;
            let near = |c: Cell| ((c.0 - start.0).abs() + (c.2 - start.2).abs()) as u32 * 10;
            let walked = self.run.go(&|b: &B, c: Cell| dry_spot(b, c), &near);
            self.run.walk_only = false;
            match walked {
                Ok(()) => {}
                Err(Fail::Soft(_)) => return Ok(false),
                Err(e) => return Err(e),
            }
        }
        for _ in 0..4 {
            let feet = self.run.body.feet();
            let endermen_close = self.run.body.endermen().iter().filter(|e| (e.pos.0 - f64::from(feet.0)).powi(2) + (e.pos.2 - f64::from(feet.2)).powi(2) <= 64.0).count() as u32;
            if self.run.body.hostiles_near(feet, 8.0).saturating_sub(endermen_close) == 0 {
                break;
            }
            match self.run.body.fight_around(REST_SLICE_MS) {
                Ok(_) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let feet = self.run.body.feet();
        if !dry_spot(&self.run.body, feet) {
            return Ok(false);
        }
        // no staircase here: the cover is a hut or a hillside cell where the bot stands
        let built = if walled_here(&self.run.body, feet) { self.run.build_hut() } else { self.run.dig_in_with(false) };
        match built {
            Ok(_) => {}
            Err(Fail::Soft(_)) => return Ok(false),
            Err(e) => return Err(e),
        }
        Ok(cover_here(&self.run.body, self.run.body.feet()))
    }

    /// Rise out of the water, one block at a time, until feet and head are in the air.
    fn come_up(&mut self) -> Res<()> {
        for _ in 0..40 {
            let f = self.run.body.feet();
            if !(water_at(&self.run.body, f) || water_at(&self.run.body, (f.0, f.1 + 1, f.2))) {
                break;
            }
            self.run.body.swim_up()?;
        }
        Ok(())
    }
}

impl<B: Body> EnderBody for RunEnder<'_, B> {
    fn health(&self) -> f32 { self.run.body.health() }
    fn strong(&self) -> bool { strong(&self.run.body) }
    fn raining(&self) -> bool { self.run.body.raining() }
    fn count(&self, item: &str) -> u32 { self.run.body.count(item) }
    fn endermen(&self) -> Vec<Ender> { self.run.body.endermen() }
    fn take_cover(&mut self) -> Res<bool> {
        if self.find_cover()? {
            return Ok(true);
        }
        // no cover to walk to or dig into: build it on the spot
        self.build_cover()
    }
    fn look_down(&mut self) -> Res<()> {
        let p = cell_feet(self.run.body.feet());
        self.run.body.look_at_point((p.x, p.y - 3.0, p.z))
    }
    fn stare_at(&mut self, id: i32) -> Res<()> {
        let Some(e) = self.run.body.endermen().into_iter().find(|e| e.id == id) else { return soft("that enderman is gone") };
        self.run.body.look_at_point((e.pos.0, e.pos.1 + EYE, e.pos.2))
    }
    fn fight(&mut self, millis: u64) -> Res<bool> { self.run.body.fight_around(millis) }
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()> { self.run.body.collect(items, radius) }
    fn explore(&mut self) -> Res<()> {
        if self.run.body.dimension() == Some(Dim::Nether) {
            return self.explore_nether();
        }
        // a warped forest has the most endermen: head for its nylium when one is in view
        let feet = self.run.body.feet();
        if let Some(c) = warped_clue(&|c| name_at(&self.run.body, c), feet, 48, feet.1 + 12, feet.1 - 24) {
            self.clue = Some(c);
        }
        if let Some(at) = self.clue {
            let near = |c: Cell| (c.0 - at.0).abs() + (c.2 - at.2).abs() <= 6;
            if near(feet) {
                // got there and nothing is about: forget it, look further
                self.clue = None;
            } else {
                return self.run.go(&|_, c| near(c), &|c| ((c.0 - at.0).abs() + (c.2 - at.2).abs()) as u32 * 10);
            }
        }
        self.run.explore_surface(&mut self.explorer)
    }
    fn rest(&mut self, millis: u64) -> Res<()> {
        // short slices: between them the guard acts, and a hit, a hostile close by or water ends
        // the rest early so the hunt looks again
        let hp = self.run.body.health();
        let mut left = millis;
        while left > 0 {
            let slice = left.min(REST_SLICE_MS);
            self.run.body.rest(slice)?;
            left -= slice;
            self.run.upkeep()?;
            let feet = self.run.body.feet();
            if water_at(&self.run.body, feet) || water_at(&self.run.body, (feet.0, feet.1 + 1, feet.2)) {
                return self.come_up();
            }
            let f = (f64::from(feet.0), f64::from(feet.2));
            let endermen_close = self.run.body.endermen().iter().filter(|e| (e.pos.0 - f.0).powi(2) + (e.pos.2 - f.1).powi(2) <= 64.0).count() as u32;
            let others = self.run.body.hostiles_near(feet, 8.0).saturating_sub(endermen_close);
            if self.run.body.health() < hp - 0.5 || others > 0 {
                // defend: swing at what came (a body that cannot fight just returns), then look again
                match self.run.body.fight_around(REST_SLICE_MS) {
                    Ok(_) | Err(Fail::Soft(_)) => {}
                    Err(e) => return Err(e),
                }
                return Ok(());
            }
        }
        Ok(())
    }
}

/// A sword and either armor (what the readiness gate asks of every fight) or food in the pack.
/// The hunt never trades blows in the open: it stands under a roof two up, where a 2.9 tall
/// enderman cannot reach, so armor is not needed there. Iron armor would cost the speedrun about
/// 24 ingots worth of smelting (over 4 minutes); standing in cover costs nothing.
pub fn strong<B: Body>(b: &B) -> bool {
    let inv = b.carried();
    let food = inv.items.iter().any(|(n, c)| *c > 0 && crate::survival::act::tables::nutrition(n).is_some());
    (b.armor_points() >= super::readiness::MIN_ARMOR || food) && super::gear_pick::best_sword(&inv).is_some()
}

/// What the choice between bartering and hunting looks at.
pub fn options<B: Body>(b: &B) -> Options {
    let gold = b.count("gold_ingot");
    Options {
        gold_ingots: gold,
        // trading only makes sense with the gold in hand; the Nether trip comes with it
        piglins: gold >= barter::ingots_budget(1),
        gold_armor: ["golden_helmet", "golden_chestplate", "golden_leggings", "golden_boots"].iter().any(|n| b.count(n) > 0),
        // never a reason to give up: with none in view the hunt searches (toward a warped forest
        // seen or remembered, else over the surface) instead of stopping
        endermen: true,
        strong: strong(b),
    }
}

/// Stage 3b: carry `n` ender pearls. Barter when gold makes it cheaper, otherwise hunt endermen.
pub fn get_pearls<B: Body>(run: &mut Run<B>, n: u32) -> Outcome {
    let start = run.body.count("ender_pearl");
    let need = n.saturating_sub(start);
    if need == 0 {
        return Outcome::Done;
    }
    let o = options(&run.body);
    let Some(source) = choose_source(need, &o) else {
        return Outcome::Stuck("no way to get ender pearls: no piglin gold, and no endermen about or not strong enough".into());
    };
    if source == Source::Barter {
        match run.body.barter_pearls(need, barter::ingots_budget(need).min(o.gold_ingots)) {
            Ok(_) if run.body.count("ender_pearl") >= n => return Outcome::Done,
            Ok(_) => {}
            Err(super::body::Fail::Soft(why)) => run.say(format!("bartering failed: {why}")),
            Err(e) => return Outcome::Interrupted(e.to_string()),
        }
    }
    let still = n.saturating_sub(run.body.count("ender_pearl"));
    let mut ender = RunEnder { run, explorer: Explorer::default(), clue: None };
    match hunt(&mut ender, still) {
        Ok(_) => Outcome::Done,
        Err(super::body::Fail::Soft(why)) => Outcome::Stuck(why),
        Err(e) => Outcome::Interrupted(e.to_string()),
    }
}
