//! The whole fight as one decision per tick: safety first (void, breath, fireballs), then the
//! crystals, then the dragon, then the exit.

use super::cage::CageJob;
use super::crystals::{shoot_open, Spike};
use super::dragon::{self, Phase};
use super::{breath, endermen, void, Crystal, EndAct, Obs};
use crate::world::{BlockPos, Vec3};

/// Why the fight stops when no arrow can be shot at the crystals (see [`no_ammo`]).
pub const NO_ARROWS: &str = "the End crystals fall only to arrows, and no bow with arrows is carried: the dragon run needs a bow and arrows before the fight";

/// The crystals stand and nothing can be shot at them: no bow, or no arrow left. The fight then
/// stops with [`NO_ARROWS`] rather than idling until the time runs out.
pub fn no_ammo(crystals: &[Crystal], has_bow: bool, arrows: i32) -> bool {
    !crystals.is_empty() && !(has_bow && arrows > 0)
}

/// What to do once the dragon is dead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Portal,
    Stay,
}

pub struct Fight {
    pub exit: Exit,
    cage: Option<CageJob>,
    /// The firing spot being walked to, per crystal id (searching it every tick is slow).
    spot: Option<(i32, Vec3)>,
    /// The island to reach first (the spawn platform lies across a void gap from it).
    goal: Option<Vec3>,
    crossings: u32,
    /// The last approach act logged (each change is logged once, so a stall shows its act).
    logged: String,
    /// The pillar being built beside a wall: the cell its blocks are placed in.
    pillar: Option<BlockPos>,
}

impl Fight {
    pub fn new(exit: Exit) -> Fight {
        Fight { exit, cage: None, spot: None, goal: None, crossings: 0, logged: String::new(), pillar: None }
    }

    /// Walk or bridge to the island around `goal` before anything else.
    pub fn approaching(mut self, goal: Vec3) -> Fight {
        self.goal = Some(goal);
        self
    }

    /// Open crystals first (nearest to the bot), then caged ones.
    fn crystals(&mut self, o: &Obs) -> Option<EndAct> {
        if let Some(job) = self.cage.as_mut().filter(|j| !j.done(o)) {
            return Some(job.step(o));
        }
        self.cage = None;
        if let Some(c) = o.crystals.iter().filter(|c| !c.caged).min_by(|a, b| o.feet.dist(a.pos).total_cmp(&o.feet.dist(b.pos))) {
            if let Some((_, to)) = self.spot.filter(|(id, to)| *id == c.id && o.feet.horiz_dist(*to) > 0.4) {
                return Some(EndAct::Walk { to });
            }
            let act = shoot_open(o, c);
            if act == EndAct::Idle && o.arrows > 0 {
                if let Some(spike) = Spike::of(c.pos) {
                    let mut job = CageJob::tower(spike);
                    let act = job.step(o);
                    self.cage = Some(job);
                    return Some(act);
                }
            }
            self.spot = if let EndAct::Walk { to } = act { Some((c.id, to)) } else { None };
            return Some(act);
        }
        let c = o.crystals.iter().find(|c| c.caged)?;
        let spike = Spike::of(c.pos)?;
        let mut job = CageJob::new(spike);
        let act = job.step(o);
        self.cage = Some(job);
        Some(act)
    }

    pub fn step(&mut self, o: &Obs, charged: bool) -> EndAct {
        // 0. in the air over the void: a block under the feet first of all
        if let Some(a) = void::clutch(o.grid, o.feet, o.on_ground, o.blocks) {
            return a;
        }
        // 0a. standing in breath: out of the cloud before anything else (a bridge run, a pillar or an
        // approach that idles in the air would otherwise keep the bot in it)
        if let Some(a) = breath::avoid(o.grid, o.feet, o.clouds) {
            return a;
        }
        // 0b. a pillar in progress: the jump's apex must place its block, so the pillar's act is kept
        // up in the air (the approach idles there, which never placed one live)
        if !o.on_ground {
            if let Some(cell) = self.pillar {
                return EndAct::Rise { place: cell };
            }
        }
        // 0c. getting to the island across the gap (the guard blocks would fight the bridge)
        if let Some(g) = self.goal {
            match super::route::approach(o, g, self.crossings) {
                Ok(Some(a)) => {
                    self.crossings += u32::from(matches!(a, EndAct::Cross { .. }));
                    self.pillar = if let EndAct::Rise { place } = a { Some(place) } else { None };
                    let s = format!("{a:?}");
                    if s != self.logged {
                        eprintln!("end: approach {a:?} at {:?} on_ground {} blocks {}", o.feet, o.on_ground, o.blocks);
                        self.logged = s;
                    }
                    return a;
                }
                Ok(None) if o.on_ground => {
                    self.goal = None;
                    self.pillar = None;
                }
                Ok(None) => {}
                Err(why) => {
                    eprintln!("end: no way to the island from {:?}: {why}; the fight carries on here", o.feet);
                    self.goal = None;
                    self.pillar = None;
                }
            }
        }
        // 2. fireballs (breath clouds were handled above)
        if let Some(a) = breath::shield_fireball(o.feet, o.projectiles) {
            return a;
        }
        // 3. crystals, then the dragon
        let act = if let Some(a) = self.crystals(o) {
            a
        } else if let Some(d) = o.dragon {
            match dragon::phase_of(o, &d) {
                Phase::Perched => dragon::strike(o, &d, charged),
                Phase::Charging => EndAct::Shield { face: d.pos },
                // no shot from here (the dragon is out of range or no clear line): wait at the island
                // centre, not where the bot stands (the spawn platform, the end of a bridge)
                _ => match dragon::shoot_flying(o, &d) {
                    EndAct::Idle => centre_walk(o),
                    shot => shot,
                },
            }
        } else if o.dragon_dead {
            // the dragon died: into the exit portal (or stay)
            if self.exit == Exit::Portal { exit_walk(o) } else { EndAct::Idle }
        } else {
            // lost sight, not dead: the server removes a dragon that is out of tracking range too,
            // so go back to the island centre and wait there for it to come into view
            centre_walk(o)
        };
        let act = match act {
            EndAct::Walk { to } => walk_or_guard(o, super::route::next_step(o.grid, o.feet, to)),
            other => other,
        };
        // standing still (a shot, a hold, a strike) at the edge: a guard block first, so that a
        // stumble does not end in the void. A walk is never guarded this way: on a one-block bridge
        // every cell is within the margin, and a guard there is placed forever instead of walking.
        let towering = self.cage.is_some();
        let act = if !towering && !matches!(act, EndAct::Walk { .. }) && !void::safe_stand(o.grid, o.feet, void::EDGE_MARGIN) {
            void::guard_block(o.grid, o.feet).unwrap_or(act)
        } else {
            act
        };
        look_guard(o, act)
    }
}

/// A walk is taken only along floor: when the bot stands on floor, the straight line to `to` must
/// be floored all the way (`next_step` falls back to the raw target when no floored path exists,
/// and that line can leave the platform). Otherwise the bot waits instead.
fn walk_or_guard(o: &Obs, to: Vec3) -> EndAct {
    let (x, y, z) = (to.x.floor() as i32, o.feet.y.floor() as i32, to.z.floor() as i32);
    if void::void_column(o.grid, x, y, z) {
        return EndAct::Idle;
    }
    let on_floor = o.grid.kind(crate::world::BlockPos::new(o.feet.x.floor() as i32, y - 1, o.feet.z.floor() as i32)).is_solid();
    if on_floor && !super::route::straight_ok(o.grid, o.feet, to) {
        return EndAct::Idle;
    }
    EndAct::Walk { to }
}

/// A shot or a hold that would stare at an enderman is replaced by looking at the floor.
fn look_guard(o: &Obs, act: EndAct) -> EndAct {
    if let EndAct::Shoot { yaw, pitch, .. } = act {
        if endermen::any_stare(o.grid, o.feet, yaw, pitch, o.enders, o.helmet) {
            return EndAct::Hold { face: Vec3::new(o.feet.x, o.feet.y - 1.0, o.feet.z) };
        }
    }
    act
}

/// After the dragon: step into the exit portal. Down from a tower first (never fly), then walk
/// to the portal cell (or the fountain's foot while it is not seen), staying off the void edge.
fn exit_walk(o: &Obs) -> EndAct {
    walk_to(o, o.portal.unwrap_or(Vec3::new(dragon::FOUNTAIN.0, o.feet.y, dragon::FOUNTAIN.1)))
}

/// The island centre (the fountain), where a dragon that is out of sight is waited for.
fn centre_walk(o: &Obs) -> EndAct {
    walk_to(o, Vec3::new(dragon::FOUNTAIN.0, o.feet.y, dragon::FOUNTAIN.1))
}

/// Walk to `to` on the island, the guard blocks keeping off the void edge.
fn walk_to(o: &Obs, to: Vec3) -> EndAct {
    if o.feet.horiz_dist(to) < 0.3 {
        return EndAct::Idle;
    }
    // a step into the void is never taken (a guard block is for standing still, see `step`: placing
    // blocks to advance would walk the bot across a gap until its blocks run out)
    let step = Vec3::new(o.feet.x + (to.x - o.feet.x).clamp(-1.0, 1.0), o.feet.y, o.feet.z + (to.z - o.feet.z).clamp(-1.0, 1.0));
    if void::void_column(o.grid, step.x.floor() as i32, o.feet.y.floor() as i32, step.z.floor() as i32) {
        return EndAct::Idle;
    }
    EndAct::Walk { to }
}
