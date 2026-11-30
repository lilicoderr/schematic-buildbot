//! Carrying out one tick's decision with vanilla-legal packets.

use super::body::BLOCKING_STEP;
use super::fighter::Fighter;
use super::world_grid::WorldGrid;
use super::gear::{best_weapon, sweep_safe};
use super::kit;
use super::sight::{eye, eye_distance, hit_point};
use super::view::Decision;
use super::wire;
use crate::motion::{SPRINT_STEP, WALK_STEP};
use crate::nav::{cell_feet, Cell};
use crate::survival::act::dig::dig_packet;
use crate::survival::act::error::Result;
use crate::world::{look_at, BlockPos, Face, Vec3};

/// player_action "release use item".
const RELEASE_USE: i32 = 5;

impl Fighter {
    pub fn lower_shield(&mut self) -> Result<()> {
        if self.blocking {
            self.hands.client.seq += 1;
            let b = dig_packet(RELEASE_USE, BlockPos::new(0, 0, 0), Face::Down, 0);
            self.hands.client.conn.send(wire::SB_PLAYER_ACTION, b.as_slice())?;
            self.blocking = false;
        }
        Ok(())
    }

    fn raise_shield(&mut self) -> Result<()> {
        if !self.blocking && kit::has_shield(&self.hands) {
            let c = &mut self.hands.client;
            c.seq += 1;
            let b = wire::raise_shield(c.seq, c.yaw, c.pitch);
            c.conn.send(wire::SB_USE_ITEM, b.as_slice())?;
            self.blocking = true;
        }
        Ok(())
    }

    pub(super) fn sprint(&mut self, on: bool) -> Result<()> {
        let on = on && self.hands.vitals.food > 6 && !self.blocking;
        if on != self.sprinting {
            self.hands.client.set_sprint(on)?;
            self.sprinting = on;
        }
        Ok(())
    }

    fn face(&mut self, point: Vec3) {
        let (yaw, pitch) = look_at(eye(self.body.feet), point);
        (self.hands.client.yaw, self.hands.client.pitch) = (yaw, pitch);
    }

    /// Move one tick (along `path` at `stride`), report position and view, and end the tick.
    pub(super) fn advance(&mut self, path: &mut Vec<Cell>, stride: f64) -> Result<()> {
        self.resync_body();
        let (walk, jump) = self.body.follow(path, stride);
        let h = &mut self.hands;
        let grid = WorldGrid::new(h.client.ver.tables, &h.client.chunks, self.body.feet);
        self.body.step(&grid, walk, jump);
        h.client.feet = self.body.feet;
        h.client.send_pos_look(self.body.on_ground)?;
        self.stats.ticks += 1;
        self.since_swing += 1;
        self.tracker.tick();
        self.hands.tick()
    }

    /// One tick of a dodge: the wished step and jump are given, not followed along a path.
    fn advance_direct(&mut self, walk: (f64, f64), jump: bool) -> Result<()> {
        self.resync_body();
        let h = &mut self.hands;
        let grid = WorldGrid::new(h.client.ver.tables, &h.client.chunks, self.body.feet);
        self.body.step(&grid, walk, jump);
        h.client.feet = self.body.feet;
        h.client.send_pos_look(self.body.on_ground)?;
        self.stats.ticks += 1;
        self.since_swing += 1;
        self.tracker.tick();
        self.hands.tick()
    }

    /// Look at the mob, check the hit is still legal, swing, and walk `path` in the same tick.
    fn strike(&mut self, id: i32, aim: Vec3, sprint: bool, mut path: Vec<Cell>) -> Result<()> {
        // only a tracked hostile mob (never anything else) can be hit
        let Some(mob) = self.tracker.mob(id).cloned() else { return self.advance(&mut Vec::new(), 0.0) };
        let sword = kit::held(&self.hands).is_some_and(|w| w.ends_with("_sword"));
        if sword && !sweep_safe(mob.pos, &self.tracker.bystanders()) {
            return self.switch_off_sword();
        }
        // a vanilla client releases the shield and swings in the same tick
        self.lower_shield()?;
        self.face(aim);
        self.sprint(sprint)?;
        let moving = path.len() > 1;
        if !moving {
            self.hands.client.send_pos_look(self.body.on_ground)?;
        }
        let hit = {
            let h = &self.hands;
            let grid = WorldGrid::new(h.client.ver.tables, &h.client.chunks, self.body.feet);
            hit_point(&grid, self.body.feet, &mob)
        };
        let legal = hit.is_some();
        self.last_strike_sent = legal;
        if legal {
            self.hands.client.conn.send(wire::SB_INTERACT, wire::attack(mob.id()).as_slice())?;
            self.hands.client.swing()?;
            self.since_swing = 0;
            self.stats.swings += 1;
        }
        if std::env::var_os("SURVIVAL_DIAG").is_some() {
            let ed = eye_distance(self.body.feet, &mob);
            eprintln!("diag strike id={} legal={legal} hit_point={hit:?} eye_dist={ed:.2} attack_sent={legal}", mob.id());
        }
        self.sprint(false)?;
        if moving {
            // the swing was judged from where the body stands now; the step follows it
            return self.advance(&mut path, WALK_STEP);
        }
        self.stats.ticks += 1;
        self.since_swing += 1;
        self.tracker.tick();
        self.hands.tick()
    }

    fn switch_off_sword(&mut self) -> Result<()> {
        if let Some(axe) = best_weapon(&kit::carried(&self.hands), false) {
            self.hands.equip(axe)?;
            self.since_swing = 0;
        }
        self.advance(&mut Vec::new(), 0.0)
    }

    /// Put the bow away: the weapon back in hand, which also ends a draw without an arrow.
    fn stow_bow(&mut self) -> Result<()> {
        if self.drawn > 0 || kit::held(&self.hands) == Some("bow") {
            self.drawn = 0;
            if let Some(weapon) = super::supply_live::sturdy_weapon(&self.hands) {
                self.hands.equip(weapon)?;
            }
            self.since_swing = 0;
        }
        Ok(())
    }

    /// Hold the bow toward (`yaw`, `pitch`) and let go once it is drawn. Aimed at mobs only: the
    /// decision gets its aim from tracked hostiles.
    fn shoot(&mut self, yaw: f32, pitch: f32, release: bool) -> Result<()> {
        self.lower_shield()?;
        self.sprint(false)?;
        if kit::held(&self.hands) != Some("bow") {
            self.hands.equip("bow")?;
            self.drawn = 0;
        }
        (self.hands.client.yaw, self.hands.client.pitch) = (yaw, pitch);
        if self.drawn == 0 {
            let c = &mut self.hands.client;
            c.seq += 1;
            let b = wire::draw_bow(c.seq, c.yaw, c.pitch);
            c.conn.send(wire::SB_USE_ITEM, b.as_slice())?;
        }
        self.drawn += 1;
        if release {
            self.hands.client.seq += 1;
            let b = dig_packet(RELEASE_USE, BlockPos::new(0, 0, 0), Face::Down, 0);
            self.hands.client.conn.send(wire::SB_PLAYER_ACTION, b.as_slice())?;
            self.drawn = 0;
            self.stats.arrows += 1;
        }
        self.advance(&mut Vec::new(), 0.0)
    }

    /// One tick of `decision`.
    pub fn execute(&mut self, decision: Decision) -> Result<()> {
        if !matches!(decision, Decision::Shoot { .. }) {
            self.stow_bow()?;
        }
        match decision {
            Decision::Shoot { yaw, pitch, release } => self.shoot(yaw, pitch, release),
            Decision::Strike { id, aim, sprint, path } => self.strike(id, aim, sprint, path),
            Decision::Block { face, mut path } => {
                self.sprint(false)?;
                self.face(face);
                self.raise_shield()?;
                self.advance(&mut path, BLOCKING_STEP)
            }
            Decision::Move { mut path, face, sprint, .. } => {
                self.lower_shield()?;
                // sprinting is only possible forwards
                let forward = face.is_none();
                self.sprint(sprint && forward)?;
                let stride = if self.sprinting { SPRINT_STEP } else { WALK_STEP };
                match face {
                    Some(point) => self.face(point),
                    None => {
                        if let Some(next) = path.iter().find(|c| cell_feet(**c).horiz_dist(self.body.feet) > 0.35) {
                            let t = cell_feet(*next);
                            self.face(Vec3::new(t.x, eye(self.body.feet).y, t.z));
                        }
                    }
                }
                self.advance(&mut path, stride)
            }
            Decision::Dodge { walk, jump, face } => {
                self.lower_shield()?;
                self.sprint(true)?;
                if let Some(point) = face {
                    self.face(point);
                }
                self.advance_direct(walk, jump)
            }
            Decision::Hold { face } => {
                self.lower_shield()?;
                self.sprint(false)?;
                self.face(face);
                self.advance(&mut Vec::new(), 0.0)
            }
            Decision::Eat => self.eat_tick(),
            Decision::StopEat => self.stop_eating(),
            Decision::Rise { place } => self.rise(place),
            Decision::Pour { at } => self.pour(at),
            Decision::WallIn => self.wall_in(),
            Decision::Place { at } => self.place_tactical(at),
            Decision::Open { at } => self.open_tactical(at),
            Decision::Done => {
                self.lower_shield()?;
                self.sprint(false)?;
                self.advance(&mut Vec::new(), 0.0)
            }
        }
    }

}
