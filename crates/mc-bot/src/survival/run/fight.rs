//! The combat layer in the hook: a [`Fighter`] is a [`Body`] (through its hands), and
//! [`CombatGuard`] lets it fight while a hostile mob is near.

use super::body::{Body, CraftJob, Fail, Res, SmeltJob};
use super::guard::Guard;
use super::hands::sorted;
use crate::nav::Cell;
use crate::survival::combat::fighter::Fighter;
use crate::survival::combat::mobs::{MobKind, BOW_RANGE};
use crate::survival::combat::run::Outcome;
use crate::survival::combat::tactics::ENGAGE;
use crate::survival::plan::Inventory;
use crate::world::BlockPos;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const LONGEST_FIGHT: Duration = Duration::from_secs(30);
/// A mob given up on counts again this close, but only if it hurt the bot since or after a pause.
const AT_ARMS_LENGTH: f64 = 4.0;
const RETRY: Duration = Duration::from_secs(20);

/// When a mob was given up on, and the health then.
type GivenUp = HashMap<i32, (Instant, f32)>;

/// Whether the mobs seen (id, distance, drawing a bow at the bot) call for a fight. A skeleton
/// drawn on the bot is always fought: one given up on keeps shooting from wherever it stands.
pub fn engages(seen: &[(i32, f64, bool)], given_up: &GivenUp, now: Instant, health: f32) -> bool {
    seen.iter().any(|&(id, d, aimed)| {
        let again = |&(at, then): &(Instant, f32)| d < AT_ARMS_LENGTH && (health < then || now.duration_since(at) >= RETRY);
        d < ENGAGE && (aimed && d < BOW_RANGE + 3.0 || given_up.get(&id).is_none_or(again))
    })
}

#[derive(Default)]
pub struct CombatGuard {
    /// Mobs a fight could not get at (or get away from the bot).
    given_up: GivenUp,
    /// The cells the bot stood in, oldest first: the way back from a creeper.
    trail: Vec<Cell>,
    /// Where the bot last walled a creeper off.
    sealed: Option<Cell>,
}

const TRAIL: usize = 48;

impl CombatGuard {
    /// After a fight that landed no blow and left them there, stop starting fights over these.
    fn give_up_on(&mut self, seen: &[(i32, f64, bool)], now: Instant, health: f32) {
        self.given_up.extend(seen.iter().filter(|s| s.1 < ENGAGE).map(|s| (s.0, (now, health))));
    }
}

fn seen(fighter: &Fighter) -> Vec<(i32, f64, bool)> {
    let feet = fighter.hands.client.feet;
    fighter.tracker.mobs().iter().map(|m| (m.id(), m.pos.dist(feet), m.drawing && m.kind() == MobKind::Skeleton)).collect()
}

impl Guard<Fighter> for CombatGuard {
    fn watch(&mut self, fighter: &mut Fighter) -> Res<bool> {
        fighter.sense();
        let feet = Body::feet(fighter);
        if self.trail.last() != Some(&feet) {
            self.trail.push(feet);
            if self.trail.len() > TRAIL {
                self.trail.remove(0);
            }
        }
        // creepers alone: keep the gap rather than start a fight (a bow or a strike and back
        // is the fight code's, when the plan says so)
        let all = seen(fighter);
        let creepers = fighter.creepers().len();
        if creepers > 0 && all.iter().filter(|s| s.1 < ENGAGE).count() == creepers && super::creeper::keep_away(fighter, &mut self.trail, &mut self.sealed)? {
            return Ok(true);
        }
        if !engages(&seen(fighter), &self.given_up, Instant::now(), fighter.hands.vitals.health) {
            return Ok(false);
        }
        let (swings, kills) = (fighter.stats.swings, fighter.stats.kills);
        let report = fighter.fight(LONGEST_FIGHT);
        let report = sorted(&fighter.hands, report)?;
        if report.outcome == Outcome::Died {
            return Err(Fail::Died);
        }
        let idle = report.stats.swings == swings && report.stats.kills == kills;
        if idle || report.outcome != Outcome::Won {
            self.give_up_on(&seen(fighter), Instant::now(), fighter.hands.vitals.health);
        }
        Ok(true)
    }
}

#[rustfmt::skip]
impl Body for Fighter {
    fn nether(&mut self) -> Option<&mut dyn crate::survival::nether::body::NetherBody> { Some(self) }
    fn end_body(&mut self) -> Option<&mut dyn crate::survival::end::driver::EndBody> { Some(self) }
    fn dimension(&self) -> Option<crate::survival::nether::dimension::Dim> { self.world_dim }
    fn use_portal(&mut self) -> Res<()> { super::portal_live::cross(self) }
    fn feet(&self) -> Cell { Body::feet(&self.hands) }
    fn block(&self, p: BlockPos) -> Option<&'static str> { self.hands.block(p) }
    fn carried(&self) -> Inventory { self.hands.carried() }
    fn free_slots(&self) -> usize { self.hands.free_slots() }
    fn food(&self) -> i32 { Body::food(&self.hands) }
    fn step(&mut self, to: Cell) -> Res<()> { self.hands.step(to) }
    fn swim_up(&mut self) -> Res<()> { self.hands.swim_up() }
    fn boat_across(&mut self, x: i32, z: i32) -> Res<Cell> { self.hands.boat_across(x, z) }
    fn dig(&mut self, p: BlockPos) -> Res<()> { Body::dig(&mut self.hands, p) }
    fn can_reach(&self, p: BlockPos) -> bool { self.hands.can_reach(p) }
    fn bridge(&mut self, item: &str, floor: BlockPos) -> Res<()> { self.hands.bridge(item, floor) }
    fn pillar(&mut self, item: &str) -> Res<()> { self.hands.pillar(item) }
    fn place_nearby(&mut self, item: &str) -> Res<BlockPos> { Body::place_nearby(&mut self.hands, item) }
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()> { Body::collect(&mut self.hands, items, radius) }
    fn craft(&mut self, job: &CraftJob, table: Option<BlockPos>) -> Res<()> { Body::craft(&mut self.hands, job, table) }
    fn smelt(&mut self, furnace: BlockPos, job: &SmeltJob) -> Res<()> { Body::smelt(&mut self.hands, furnace, job) }
    fn deposit(&mut self, chest: BlockPos, items: &[(String, u32)]) -> Res<Vec<(String, u32)>> { self.hands.deposit(chest, items) }
    fn withdraw(&mut self, chest: BlockPos, item: &str, count: u32) -> Res<u32> { self.hands.withdraw(chest, item, count) }
    fn eat(&mut self) -> Res<()> { Body::eat(&mut self.hands) }
    fn strong(&mut self) -> Option<&mut dyn crate::survival::stronghold::body::StrongBody> { Some(&mut self.hands) }
    fn respawn(&mut self) -> Res<()> {
        self.hands.respawn()?;
        self.tracker.forget_all();
        self.memory = Default::default();
        (self.blocking, self.sprinting) = (false, false);
        self.sense();
        Ok(())
    }
    fn rest(&mut self, millis: u64) -> Res<()> {
        let r = self.hands.rest(millis);
        // the tracker only learns of spawns when the packets are applied: a camp that only rests
        // (waiting for blazes to show) must not stay blind to them
        self.sense();
        r
    }
    fn is_night(&self) -> bool { self.hands.is_night() }
    fn day_time(&self) -> Option<i64> { self.hands.day_time }
    fn place_bed(&mut self, item: &str, foot: BlockPos, toward: (i32, i32)) -> Res<()> { Body::place_bed(&mut self.hands, item, foot, toward) }
    fn sleep_in_bed(&mut self, at: BlockPos) -> Res<()> { Body::sleep_in_bed(&mut self.hands, at) }
    fn wake_up(&mut self) -> Res<()> { Body::wake_up(&mut self.hands) }
    fn health(&self) -> f32 { self.hands.vitals.health }
    fn hostiles_near(&self, at: Cell, radius: f64) -> u32 {
        let at = crate::nav::cell_feet(at);
        self.tracker.mobs().iter().filter(|m| m.pos.dist(at) <= radius).count() as u32
    }
    fn foes(&self) -> Vec<super::body::Foe> {
        use crate::survival::combat::mobs::MobKind;
        self.tracker
            .mobs()
            .iter()
            .filter(|m| m.kind() != MobKind::Other(super::endermen::ENDERMAN))
            .map(|m| super::body::Foe { at: crate::nav::feet_cell(m.pos), skeleton: m.kind() == MobKind::Skeleton })
            .collect()
    }
    fn worn_armor(&self) -> Vec<&'static str> {
        (5..9).filter_map(|i| crate::survival::combat::kit::name_at(&self.hands, i)).collect()
    }
    fn wear_best(&mut self) -> Res<()> {
        Body::wear_best(&mut self.hands)?;
        // the shield into the off hand, the best weapon in the main hand (nothing else does)
        let _ = crate::survival::combat::kit::equip_all(&mut self.hands);
        Ok(())
    }
    fn armor_points(&self) -> u32 { crate::survival::combat::kit::armor_points(&self.hands) }
    fn has_shield(&self) -> bool { crate::survival::combat::kit::has_shield(&self.hands) }
    fn has_bow(&self) -> bool { crate::survival::combat::kit::carried(&self.hands).contains(&"bow") }
    fn threat(&self) -> super::arbiter::Threat {
        use crate::survival::combat::mobs::{MobKind, BOW_RANGE, FUSE_TICKS};
        let feet = self.hands.client.feet;
        let mut t = super::arbiter::Threat { sword_damage: crate::survival::combat::kit::strength(&self.hands).weapon_damage, ..Default::default() };
        let mut nearest = f64::MAX;
        for m in self.tracker.mobs() {
            let d = m.pos.dist(feet);
            match m.kind() {
                MobKind::Creeper if d < ENGAGE => {
                    t.creeper = true;
                    if m.swelling {
                        t.fuse = t.fuse.max(m.swell_ticks as f32 / FUSE_TICKS as f32);
                    }
                    continue;
                }
                MobKind::Creeper => continue,
                MobKind::Skeleton => {
                    t.aimed |= m.drawing && d < BOW_RANGE;
                    if d >= super::arbiter::ARCHER_RANGE {
                        continue;
                    }
                }
                MobKind::Other(crate::data::entities::WITHER_SKELETON) if d < 6.0 => t.wither = true,
                _ if d >= super::arbiter::NEAR => continue,
                _ => {}
            }
            t.hostiles += 1;
            if d < nearest {
                (nearest, t.nearest) = (d, Some(crate::nav::feet_cell(m.pos)));
            }
        }
        t
    }
    fn blazes(&self) -> Vec<super::body::BlazeSeen> {
        use crate::survival::combat::mobs::MobKind;
        let feet = self.hands.client.feet;
        let h = &self.hands;
        let grid = crate::survival::combat::world_grid::WorldGrid::new(h.client.ver.tables, &h.client.chunks, feet);
        let balls = self.tracker.projectiles();
        let flight = |p: &crate::survival::combat::projectile::Projectile| p.kind == crate::survival::combat::projectile::Kind::Fireball && p.pos.dist(feet) < 12.0;
        let volley_on = balls.iter().any(flight);
        // a fireball that will reach the shield's front within the ticks it takes to raise it
        // a fireball at rest is no threat (a stale entry would keep the shield up for good)
        let coming = |p: &crate::survival::combat::projectile::Projectile| flight(p) && p.vel.dist(crate::world::Vec3::new(0.0, 0.0, 0.0)) > 0.05 && crate::survival::combat::projectile::arrival_within(p, feet, 1.5).is_some_and(|t| t <= 8);
        let incoming = balls.iter().any(coming);
        if incoming && std::env::var_os("SURVIVAL_DIAG").is_some() {
            for p in balls.iter().filter(|p| coming(p)) {
                eprintln!("diag incoming fireball pos=({:.1},{:.1},{:.1}) vel=({:.2},{:.2},{:.2}) me=({:.1},{:.1},{:.1})", p.pos.x, p.pos.y, p.pos.z, p.vel.x, p.vel.y, p.vel.z, feet.x, feet.y, feet.z);
            }
        }
        self.tracker.mobs().iter().filter(|m| m.kind() == MobKind::Other(crate::data::entities::BLAZE)).map(|m| super::body::BlazeSeen {
            id: m.id(),
            distance: m.pos.dist(feet),
            sees_me: crate::survival::combat::sight::mob_sees(&grid, m, feet),
            volley: m.drawing || volley_on,
            eye_dist: crate::survival::combat::sight::eye_distance(feet, m),
            dy: m.pos.y - feet.y,
            health: m.health,
            line: {
                let e = crate::survival::combat::sight::eye(feet);
                crate::survival::combat::ranged::arrow_speed(crate::survival::combat::ranged::FULL_DRAW).and_then(|sp| crate::survival::combat::ranged::solve(e, m.center(), m.vel, sp).map(|a| crate::survival::combat::ranged::path_clear(&grid, e, &a, sp))).unwrap_or(false)
            },
            incoming,
            at: (m.pos.x.floor() as i32, m.pos.z.floor() as i32),
        }).collect()
    }
    fn place_at(&mut self, item: &str, p: BlockPos) -> Res<()> {
        let r = self.hands.place_block_within(item, p, std::time::Duration::from_secs(2));
        super::hands::sorted(&self.hands, r)
    }
    fn place_jump_at(&mut self, item: &str, p: BlockPos) -> Res<()> {
        let r = self.hands.place_block_jumping(item, p);
        super::hands::sorted(&self.hands, r)
    }
    fn on_fire(&self) -> bool { self.tracker.burning }
    fn camp_move(&mut self, m: super::body::CampMove) -> Res<()> {
        use super::body::CampMove;
        use crate::survival::combat::{ranged::FULL_DRAW, sight::eye, view::Decision};
        let target = |f: &Fighter, id: i32| f.tracker.mob(id).map(|m| m.center());
        let decision = match m {
            CampMove::Shield(id) => target(self, id).map(|face| Decision::Block { face, path: Vec::new() }),
            CampMove::Strike(id) => {
                // a stand is built from the hotbar: the block (or the bow) can still be in hand
                let held = crate::survival::combat::kit::held(&self.hands);
                if !held.is_some_and(|h| h.ends_with("_sword") || h.ends_with("_axe")) {
                    if let Some(w) = crate::survival::combat::supply_live::sturdy_weapon(&self.hands) {
                        let r = self.hands.equip(w);
                        sorted(&self.hands, r)?;
                    }
                }
                target(self, id).map(|aim| Decision::Strike { id, aim, sprint: false, path: Vec::new() })
            }
            CampMove::Shoot(id) => self.tracker.mob(id).map(|m| {
                // lead and gravity: the arrow is slow and the blaze drifts; flat aim at its centre
                // only when no arc reaches it
                let e = eye(self.body.feet);
                let aim = crate::survival::combat::ranged::arrow_speed(FULL_DRAW).and_then(|sp| crate::survival::combat::ranged::solve(e, m.center(), m.vel, sp));
                let (yaw, pitch) = aim.map_or_else(|| crate::world::look_at(e, m.center()), |a| (a.yaw, a.pitch));
                Decision::Shoot { yaw, pitch, release: self.drawn >= FULL_DRAW }
            }),
            CampMove::StepOutOfFire => {
                let at = Body::feet(&self.hands);
                let free = [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().map(|d| (at.0 + d.0, at.1, at.2 + d.1)).find(|c| crate::survival::nether::blaze::good_stand(&self.hands, BlockPos::new(c.0, c.1, c.2)));
                return match free {
                    Some(c) => self.step(c),
                    None => super::body::soft("no cell to leave the fire to"),
                };
            }
        };
        if std::env::var_os("SURVIVAL_DIAG").is_some() {
            self.diag_camp_move(m);
        }
        let r = match decision {
            Some(d) => self.execute(d),
            None => self.hold(),
        };
        super::hands::sorted(&self.hands, r)
    }
    fn creepers(&self) -> Vec<Cell> {
        use crate::survival::combat::mobs::MobKind;
        self.tracker.mobs().iter().filter(|m| m.kind() == MobKind::Creeper).map(|m| crate::nav::feet_cell(m.pos)).collect()
    }
    fn wall_off(&mut self, toward: Cell) -> Res<()> {
        let feet = Body::feet(&self.hands);
        let mut placed = 0;
        let mut why = String::from("no wall cell to fill");
        for at in super::care::wall_cells(feet, toward) {
            if self.hands.is_solid(at) {
                placed += 1;
                continue;
            }
            let Some(item) = crate::survival::combat::kit::FILLERS.iter().copied().find(|f| self.hands.count_of(f) > 0) else { break };
            let r = self.hands.place_block(item, at);
            match sorted(&self.hands, r) {
                Ok(()) => {
                    self.wall_blocks.push(at);
                    placed += 1;
                }
                // the reason is kept: a silent failure cannot be read from a live run
                Err(e) => why = format!("{e:?}"),
            }
        }
        if placed == 0 { super::body::soft(format!("no block could be placed: {why}")) } else { Ok(()) }
    }
    fn toss(&mut self, item: &str, count: u32) -> Res<u32> { Body::toss(&mut self.hands, item, count) }
    fn raining(&self) -> bool { self.hands.raining }
    fn endermen(&self) -> Vec<super::endermen::Ender> {
        use crate::survival::combat::mobs::MobKind;
        let feet = self.hands.client.feet;
        let mut all: Vec<_> = self.tracker.mobs().into_iter().filter(|m| m.kind() == MobKind::Other(super::endermen::ENDERMAN)).collect();
        all.sort_by(|a, b| a.pos.dist(feet).total_cmp(&b.pos.dist(feet)));
        all.iter().map(|m| super::endermen::Ender { id: m.id(), pos: (m.pos.x, m.pos.y, m.pos.z), angry: m.aggressive }).collect()
    }
    fn look_at_point(&mut self, p: (f64, f64, f64)) -> Res<()> {
        let r = self.hands.look(crate::world::Vec3::new(p.0, p.1, p.2));
        sorted(&self.hands, r)
    }
    fn fight_around(&mut self, millis: u64) -> Res<bool> {
        let swings = self.stats.swings;
        let report = self.fight(Duration::from_millis(millis));
        let report = sorted(&self.hands, report)?;
        if report.outcome == Outcome::Died {
            return Err(Fail::Died);
        }
        Ok(self.stats.swings > swings)
    }
    fn barter_pearls(&mut self, want: u32, max_ingots: u32) -> Res<u32> {
        crate::survival::nether::barter::run(&mut super::barter_live::LiveBarter(self), want, max_ingots).map(|r| r.pearls_gained)
    }
    fn animals(&self, radius: f64) -> Vec<super::body::Animal> { Body::animals(&self.hands, radius) }
    fn attack(&mut self, id: i32) -> Res<()> { Body::attack(&mut self.hands, id) }
    fn feed(&mut self, id: i32, item: &str) -> Res<()> { Body::feed(&mut self.hands, id, item) }
    fn use_on(&mut self, item: &str, p: BlockPos) -> Res<()> { Body::use_on(&mut self.hands, item, p) }
    fn crop_age(&self, p: BlockPos) -> Option<u8> { Body::crop_age(&self.hands, p) }
}

impl Fighter {
    /// SURVIVAL_DIAG only: held item, eye to hitbox distance and height offset of the target.
    fn diag_camp_move(&self, m: super::body::CampMove) {
        use super::body::CampMove;
        let (CampMove::Strike(id) | CampMove::Shoot(id) | CampMove::Shield(id)) = m else { return };
        let Some(mob) = self.tracker.mob(id) else { return };
        let feet = self.hands.client.feet;
        let held = crate::survival::combat::kit::held(&self.hands).unwrap_or("-");
        let ed = crate::survival::combat::sight::eye_distance(feet, mob);
        eprintln!("diag camp {m:?} held={held} eye_dist={ed:.2} dy={:.2} flat={:.2} drawn={} blaze=({:.1},{:.1},{:.1}) me=({:.1},{:.1},{:.1})", mob.pos.y - feet.y, mob.pos.horiz_dist(feet), self.drawn, mob.pos.x, mob.pos.y, mob.pos.z, feet.x, feet.y, feet.z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The nether hooks of a fighting bot run on the Fighter itself (which can bridge), not on its hands.
    #[test]
    fn the_nether_body_of_a_fighter_is_the_fighter() {
        fn nether_body<B: crate::survival::nether::body::NetherBody>() {}
        nether_body::<Fighter>();
        let f: fn(&mut Fighter) -> Option<&mut dyn crate::survival::nether::body::NetherBody> = <Fighter as Body>::nether;
        let _ = f;
    }

    #[test]
    fn a_mob_that_cannot_be_got_at_stops_starting_fights() {
        let mut guard = CombatGuard::default();
        let now = Instant::now();
        let (far, close) = ([(7, 12.0, false), (9, 60.0, false)], [(7, 3.0, false)]);
        assert!(engages(&far, &guard.given_up, now, 20.0));
        guard.give_up_on(&far, now, 20.0);
        assert!(!engages(&far, &guard.given_up, now, 20.0));
        assert!(!engages(&close, &guard.given_up, now, 20.0), "close and harmless: no endless fights");
        assert!(engages(&close, &guard.given_up, now, 17.0), "it hurt the bot");
        assert!(engages(&close, &guard.given_up, now + RETRY, 20.0), "tried again after a pause");
        assert!(!engages(&far, &guard.given_up, now + RETRY, 17.0), "still left alone while far");
        assert!(engages(&[(7, 12.0, false), (9, 20.0, false)], &guard.given_up, now, 20.0), "another mob still counts");
    }

    #[test]
    fn a_skeleton_drawn_on_the_bot_is_fought_even_after_giving_up() {
        let mut guard = CombatGuard::default();
        let now = Instant::now();
        let archer = [(5, 12.0, true)];
        guard.give_up_on(&archer, now, 20.0);
        assert!(engages(&archer, &guard.given_up, now, 20.0), "it keeps shooting: not left alone");
        assert!(!engages(&[(5, 12.0, false)], &guard.given_up, now, 20.0), "idle and not aimed: left alone");
        assert!(!engages(&[(5, 30.0, true)], &guard.given_up, now, 20.0), "out of range: not counted");
    }
}
