//! The dragon fight on a live [`Fighter`]: the End's entities become a [`Snap`], and each
//! [`EndAct`] is carried out with the fighter's own packet-level actions.

use super::bed_live::bed_count;
use super::fighter::Fighter;
use super::grid::Grid;
use super::kit;
use super::sight::eye;
use super::view::{Decision, Why};
use super::wire;
use super::world_grid::WorldGrid;
use crate::nav::{feet_cell, Cell};
use crate::survival::act::error::Result;
use crate::survival::end::driver::{EndBody, Snap};
use crate::survival::end::world::head_id;
use crate::survival::end::EndAct;
use crate::survival::run::Fail;
use crate::world::{look_at, BlockPos, Vec3};

/// When to put the carved pumpkin on. Wearing one stops every enderman's anger but narrows the
/// view (the vanilla overlay), so the bow's aim suffers: `aim_with_pumpkin` says whether that
/// price is paid (off: the pumpkin is taken only for the sword phases, bow shots are nudged
/// away from endermen instead).
#[derive(Debug, Clone, Copy)]
pub struct PumpkinPolicy {
    /// Endermen near at which the pumpkin goes on (0: never).
    pub endermen: usize,
    pub aim_with_pumpkin: bool,
}

impl Default for PumpkinPolicy {
    fn default() -> Self {
        PumpkinPolicy { endermen: 3, aim_with_pumpkin: true }
    }
}

/// Cells from `from` to `to` in a straight line, one block at a time.
fn line(from: Vec3, to: Vec3) -> Vec<Cell> {
    let n = from.horiz_dist(to).ceil().max(1.0) as i32;
    let mut out: Vec<Cell> = Vec::new();
    for i in 0..=n {
        let t = f64::from(i) / f64::from(n);
        let c = feet_cell(Vec3::new(from.x + (to.x - from.x) * t, from.y, from.z + (to.z - from.z) * t));
        if out.last() != Some(&c) {
            out.push(c);
        }
    }
    out
}

/// A bar ring cell beside the crystal at its own height and a roof above it (the open pillar top
/// has neither).
fn caged(grid: &dyn Grid, crystal: Vec3) -> bool {
    let (x, y, z) = (crystal.x.floor() as i32, crystal.y.floor() as i32, crystal.z.floor() as i32);
    grid.kind(BlockPos::new(x + 2, y, z)).is_solid() && grid.kind(BlockPos::new(x, y + 2, z)).is_solid()
}

fn lost(e: std::io::Error) -> Fail {
    Fail::Lost(e.to_string())
}

impl Fighter {
    fn end_grid(&self) -> WorldGrid<'_> {
        let h = &self.hands;
        WorldGrid::new(h.client.ver.tables, &h.client.chunks, self.body.feet)
    }

    /// The end_portal block nearest to the bot within a few blocks of the fountain.
    fn portal_cell(&self) -> Option<Vec3> {
        let mut best: Option<(f64, Vec3)> = None;
        for x in -4..=4 {
            for z in -4..=4 {
                for y in 55..=75 {
                    let p = BlockPos::new(x, y, z);
                    if self.hands.block_name(p) == Some("end_portal") {
                        let c = Vec3::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5);
                        let d = self.body.feet.dist(c);
                        if best.is_none_or(|b| d < b.0) {
                            best = Some((d, c));
                        }
                    }
                }
            }
        }
        best.map(|b| b.1)
    }


    fn strike_head(&mut self, aim: Vec3) -> Result<()> {
        let Some(dragon) = self.tracker.end.dragon_id() else { return self.execute(Decision::Done) };
        if let Some(sword) = super::supply_live::sturdy_weapon(&self.hands) {
            if kit::held(&self.hands) != Some(sword) {
                self.hands.equip(sword)?;
            }
        }
        (self.hands.client.yaw, self.hands.client.pitch) = look_at(eye(self.body.feet), aim);
        self.hands.client.send_pos_look(self.body.on_ground)?;
        self.hands.client.conn.send(wire::SB_INTERACT, wire::attack(head_id(dragon)).as_slice())?;
        self.hands.client.swing()?;
        self.since_swing = 0;
        self.stats.swings += 1;
        self.execute(Decision::Done)
    }

    fn carry_out(&mut self, act: &EndAct) -> Result<()> {
        let feet = self.body.feet;
        match act {
            EndAct::Shoot { yaw, pitch, release } => self.execute(Decision::Shoot { yaw: *yaw, pitch: *pitch, release: *release }),
            EndAct::Walk { to } => self.execute(Decision::Move { path: line(feet, *to), face: None, sprint: false, why: Why::Approach }),
            EndAct::Rise { place } => {
                let above = feet.y >= f64::from(place.y) + 1.0;
                self.execute(Decision::Rise { place: above.then_some(*place) })
            }
            EndAct::Jump => self.execute(Decision::Rise { place: None }),
            EndAct::Place { at } => self.execute(Decision::Place { at: *at }),
            EndAct::Break { at } => {
                if let Err(e) = self.hands.dig_block(*at) {
                    self.hands.alive()?;
                    if self.trace {
                        eprintln!("end: dig {at:?}: {e}");
                    }
                }
                self.body = super::body::Body::at(self.hands.client.feet);
                self.execute(Decision::Done)
            }
            EndAct::Strike { aim, .. } => self.strike_head(*aim),
            EndAct::Hold { face } => self.execute(Decision::Hold { face: *face }),
            EndAct::Shield { face } => self.execute(Decision::Block { face: *face, path: Vec::new() }),
            EndAct::PlaceBed { at } => self.lay_bed(*at),
            EndAct::UseBed { at } => self.click_bed(*at),
            EndAct::Cross { goal } => {
                let dim = crate::survival::moves::clutch::Dim::End;
                match crate::survival::moves::live::cross_gap(self, *goal, false, false, dim) {
                    Ok(r) if r.done => eprintln!("end: bridge done: {} blocks placed, {} ticks", r.placed, r.ticks),
                    Ok(r) => eprintln!("end: bridge stopped ({}) after {} blocks, {} ticks at {:?}", r.reason, r.placed, r.ticks, self.body.feet),
                    Err(e) => eprintln!("end: cross the gap: {e}"),
                }
                self.execute(Decision::Done)
            }
            EndAct::Idle => self.execute(Decision::Done),
        }
    }
}

impl EndBody for Fighter {
    fn grid(&self) -> Box<dyn Grid + '_> {
        Box::new(self.end_grid())
    }

    fn snap(&self) -> Snap {
        let grid = self.end_grid();
        let end = &self.tracker.end;
        let bow = kit::bow(&self.hands, self.drawn);
        Snap {
            feet: self.body.feet,
            health: self.hands.vitals.health,
            blocks: kit::blocks(&self.hands),
            arrows: bow.arrows,
            has_bow: bow.have,
            drawn: self.drawn,
            crystals: end.crystals(|p| caged(&grid, p)),
            dragon: end.dragon(),
            enders: end.enders(),
            clouds: end.clouds(),
            projectiles: end.fireballs(),
            vel_y: self.body.vel.y,
            on_ground: self.body.on_ground,
            helmet: self.hands.head_item() == Some("carved_pumpkin"),
            phase: end.phase(),
            charged: self.since_swing >= 12,
            dragon_dead: end.dragon_dead(),
            beds: bed_count(&self.hands),
            armor: kit::armor_stats(&self.hands),
            portal: self.portal_cell(),
            exited: self.portal_cell().is_some_and(|p| self.body.feet.horiz_dist(p) < 0.5),
        }
    }

    fn act(&mut self, a: &EndAct) -> std::result::Result<(), Fail> {
        if self.hands.vitals.health <= 0.0 {
            return Err(Fail::Died);
        }
        self.dim = crate::survival::moves::clutch::Dim::End;
        // endermen about: the pumpkin goes on first (inventory work, no game tick)
        let bow_act = matches!(a, EndAct::Shoot { .. });
        let near = self.tracker.end.enders().iter().filter(|e| e.dist(self.body.feet) < 40.0).count();
        if put_pumpkin_on(&self.pumpkin, near, self.hands.count_of("carved_pumpkin") > 0, self.hands.head_item() == Some("carved_pumpkin"), bow_act) {
            self.hands.wear_head("carved_pumpkin").map_err(lost)?;
        }
        self.carry_out(a).map_err(lost)?;
        if self.hands.vitals.health <= 0.0 {
            return Err(Fail::Died);
        }
        Ok(())
    }

    fn tick(&mut self) -> std::result::Result<(), Fail> {
        self.sense();
        Ok(())
    }
}

/// Whether to put the carved pumpkin on now: enough endermen near, one carried, none worn, and
/// either the aim may suffer or this tick is no bow shot.
pub fn put_pumpkin_on(p: &PumpkinPolicy, enders_near: usize, carried: bool, worn: bool, bow_act: bool) -> bool {
    p.endermen > 0 && enders_near >= p.endermen && carried && !worn && (p.aim_with_pumpkin || !bow_act)
}
