//! Plan B: when the fight cannot be won by standing and swinging. A pure scored chooser over
//! breakout, pillar, lava bucket, retreat and dig, plus the walling helper that knocks a mob out
//! of a needed cell. The hook is `step`, called from `tactics::decide`.

use super::mobs::{Hostile, MobKind};
use super::pillar::{Pillar, BOX_BLOCKS, RISE_ARCHERS, RISE_MELEE, ROOF_BLOCKS};
use super::sight::hit_point;
use super::view::{Decision, View};
use crate::world::{BlockPos, Vec3};

/// Melee mobs within this many blocks of a wanted cell: pushing them one by one is pointless.
pub const PUSH_LIMIT: usize = 4;
/// Ring size (melee mobs within 8 blocks) that makes the bot leave the ground.
pub const CROWD: usize = 6;
/// Archers that make a fight not worth taking.
pub const ARCHER_CROWD: usize = 7;
const DOORSTEP: f64 = 1.1;
/// Health at which the wait on the tower is over, and the melee mobs left that the bot will
/// come down to fight.
pub const HEALED: f32 = 16.0;
pub const DESCEND_AT: usize = 2;
/// Decisions after a breakout in which no pillar is started.
pub const BREAKOUT_COOL: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    BreakOut,
    Pillar,
    Lava,
    Retreat,
    Dig,
}

/// What the chooser looks at.
#[derive(Debug, Clone, Copy, Default)]
pub struct Facts {
    pub melee: usize,
    pub archers: usize,
    pub spiders: usize,
    pub blocks: i32,
    pub surrounded: bool,
    pub lava_spot: bool,
    /// Archers that see the end of the quietest route, `None` without a route.
    pub retreat: Option<u32>,
    pub dig: bool,
}

/// Blocks a pillar needs: the tower, and the air box against archers.
pub fn blocks_needed(archers: bool, spiders: bool) -> i32 {
    match (archers || spiders, spiders) {
        (false, _) => RISE_MELEE,
        (true, false) => RISE_ARCHERS + BOX_BLOCKS,
        (true, true) => RISE_ARCHERS + BOX_BLOCKS + ROOF_BLOCKS,
    }
}

/// Every possible plan with its score, best first. Surrounded means breaking out, always.
pub fn score(f: &Facts) -> Vec<(Plan, f32)> {
    let mut out = Vec::new();
    if f.surrounded {
        out.push((Plan::BreakOut, 10.0));
    }
    if f.blocks >= blocks_needed(f.archers > 0, f.spiders > 0) {
        out.push((Plan::Pillar, 0.5 + 0.05 * f.melee as f32 + if f.archers > 0 || f.spiders > 0 { 0.0 } else { 0.1 }));
    }
    if f.lava_spot {
        out.push((Plan::Lava, if f.archers == 0 { 0.95 } else { 0.3 }));
    }
    if let Some(seen) = f.retreat {
        out.push((Plan::Retreat, 0.7 - 0.15 * seen as f32 - 0.04 * f.melee as f32));
    }
    if f.dig {
        out.push((Plan::Dig, 0.35));
    }
    out.retain(|p| p.1 > 0.0);
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

pub fn choose(f: &Facts) -> Option<Plan> {
    score(f).first().map(|p| p.0)
}

/// Persistent Plan B state, in `Memory`.
#[derive(Debug, Default, Clone)]
pub struct PlanMem {
    pub plan: Option<Plan>,
    pub pillar: Pillar,
    pub dir: Option<usize>,
    pub poured: bool,
    /// Coming down from the tower or box.
    pub descending: bool,
    /// Decisions left before a pillar may start after a breakout (the mobs are on its heels).
    pub cool: u32,
    /// Ticks the pillar stays unchosen after a stalled climb.
    pub ban: u32,
    /// Progress watch of the breakout.
    pub stall: super::breakout::Stall,
}

/// Mobs that stand in the cell `at` (a block cannot be placed onto them).
pub fn in_cell<'a>(v: &'a View, at: BlockPos) -> Vec<&'a Hostile> {
    let c = Vec3::new(f64::from(at.x) + 0.5, 0.0, f64::from(at.z) + 0.5);
    v.mobs.iter().filter(|m| m.pos.horiz_dist(Vec3::new(c.x, m.pos.y, c.z)) < DOORSTEP && (m.pos.y - f64::from(at.y)).abs() < 2.0).collect()
}

/// Place a block at `at`; with a mob standing there, strike it with a sprinting swing (it is
/// thrown back) and place on the next tick. `None` when too many mobs crowd the cell for
/// pushing to help: the caller switches to another plan.
pub fn place_or_push(v: &View, at: BlockPos) -> Option<Decision> {
    place_or_push_n(v, at, PUSH_LIMIT)
}

/// [`place_or_push`] with its own limit of crowding mobs (a tower waits however many there are).
pub fn place_or_push_n(v: &View, at: BlockPos, limit: usize) -> Option<Decision> {
    let blockers = in_cell(v, at);
    if blockers.is_empty() {
        return Some(Decision::Place { at });
    }
    let crowd = v.mobs.iter().filter(|m| !matches!(m.kind(), MobKind::Skeleton | MobKind::Creeper) && m.pos.horiz_dist(Vec3::new(f64::from(at.x) + 0.5, m.pos.y, f64::from(at.z) + 0.5)) < 3.0).count();
    if crowd >= limit {
        return None;
    }
    if v.charged() && !v.bow.in_hand {
        for m in blockers.iter().filter(|m| m.kind() != MobKind::Creeper) {
            if let Some(aim) = hit_point(v.grid, v.feet, m) {
                return Some(Decision::Strike { id: m.id(), aim, sprint: true, path: Vec::new() });
            }
        }
    }
    Some(Decision::Hold { face: blockers[0].center() })
}

fn counts(v: &View) -> (usize, usize, usize) {
    let spiders = v.mobs.iter().filter(|m| m.kind() == MobKind::Spider && v.feet.dist(m.pos) < 12.0).count();
    let melee = v.mobs.iter().filter(|m| !matches!(m.kind(), MobKind::Skeleton | MobKind::Creeper) && v.feet.dist(m.pos) < 12.0).count();
    (melee, super::survive::archers_on(v, v.feet).len(), spiders)
}

/// The hook: `None` leaves the decision to the normal fight logic.
pub fn step(v: &View, pm: &mut PlanMem) -> Option<Decision> {
    let (melee, archers, spiders) = counts(v);
    pm.ban = pm.ban.saturating_sub(1);
    let ring = super::breakout::surrounded(v);
    if ring && pm.plan != Some(Plan::Pillar) {
        pm.plan = Some(Plan::BreakOut);
        pm.cool = BREAKOUT_COOL;
        if let Some(d) = pm.stall.check(v) {
            return Some(d);
        }
        return super::breakout::step(v, &mut pm.dir);
    }
    if pm.plan == Some(Plan::BreakOut) {
        pm.plan = None;
        pm.dir = None;
    }
    if pm.plan != Some(Plan::BreakOut) && !ring {
        pm.stall.reset();
    }
    if pm.plan.is_none() {
        let keep = super::escape::retreat_path(v.grid, crate::nav::feet_cell(v.feet), v.mobs, 8).unwrap_or_default();
        let lava = if v.wear.lava_bucket && !pm.poured && melee >= 3 { super::bucket::pour_spot(v, &keep) } else { None };
        if let Some((at, _)) = lava {
            pm.poured = true;
            return Some(Decision::Pour { at });
        }
        // not while a mob is already on the bot: the rise takes a second, and the way out is then a breakout
        let close = v.mobs.iter().any(|m| !matches!(m.kind(), MobKind::Skeleton | MobKind::Creeper) && v.feet.horiz_dist(m.pos) < 2.5);
        pm.cool = pm.cool.saturating_sub(1);
        let crowd = (melee >= CROWD || archers >= ARCHER_CROWD) && !close && pm.cool == 0 && pm.ban == 0;
        let facts = Facts { melee, archers, spiders, blocks: v.blocks, ..Facts::default() };
        if crowd && choose(&facts) == Some(Plan::Pillar) {
            pm.plan = Some(Plan::Pillar);
            pm.pillar = Pillar::new(archers > 0, spiders > 0);
        }
    }
    if pm.plan == Some(Plan::Pillar) && pm.descending {
        let down = super::pillar::support_top(v.grid, v.feet).zip(pm.pillar.base).is_none_or(|(top, base)| top <= base);
        if down {
            (pm.plan, pm.descending) = (None, false);
            return None;
        }
        if let Some(d) = super::pillar::descend(v) {
            return Some(d);
        }
        (pm.plan, pm.descending) = (None, false);
        return None;
    }
    if pm.plan == Some(Plan::Pillar) {
        if let Some(d) = pm.pillar.step(v) {
            return Some(d);
        }
        if pm.pillar.abandoned {
            // the climb is stuck (mobs in the cell, blocks refused): fight or break out instead
            (pm.plan, pm.ban, pm.pillar) = (None, super::pillar::BAN_TICKS, Pillar::default());
            return None;
        }
        if pm.pillar.done(v) {
            let near = v.mobs.iter().min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))?;
            if v.has_food && v.me.food < 20 && v.me.health < 18.0 && super::survive::needs_food(v) {
                return Some(Decision::Eat);
            }
            // healed: shoot what stands below, and come down once few are left
            let ranged = v.mobs.iter().any(|m| matches!(m.kind(), MobKind::Skeleton | MobKind::Creeper));
            if v.me.health >= HEALED && !ranged {
                let below: Vec<&Hostile> = v.mobs.iter().collect();
                if let Some(d) = super::bowplay::shoot(v, &below) {
                    return Some(d);
                }
                if melee <= DESCEND_AT && threat_near(v) < TOWER_HOLD {
                    pm.descending = true;
                }
            }
            if pm.descending {
                return super::pillar::descend(v);
            }
            return Some(Decision::Hold { face: near.center() });
        }
        // a tower is kept while the threat stands round it (a refused block must not drive the
        // bot down into the crowd)
        if threat_near(v) >= TOWER_HOLD && super::pillar::support_top(v.grid, v.feet).zip(pm.pillar.base).is_some_and(|(top, base)| top > base) {
            let near = v.mobs.iter().min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos)))?;
            return Some(Decision::Hold { face: near.center() });
        }
        pm.plan = None;
    }
    None
}

/// Melee mobs this many within `TOWER_NEAR` blocks keep the bot on its tower.
pub const TOWER_HOLD: usize = 3;
pub const TOWER_NEAR: f64 = 6.0;

fn threat_near(v: &View) -> usize {
    v.mobs.iter().filter(|m| !matches!(m.kind(), MobKind::Skeleton | MobKind::Creeper) && v.feet.horiz_dist(m.pos) < TOWER_NEAR).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn being_surrounded_always_means_breaking_out() {
        let f = Facts { melee: 6, blocks: 30, surrounded: true, ..Facts::default() };
        assert_eq!(choose(&f), Some(Plan::BreakOut));
    }

    #[test]
    fn a_crowd_of_zombies_is_met_by_a_pillar_and_archers_need_the_box() {
        let f = Facts { melee: 6, blocks: 5, ..Facts::default() };
        assert_eq!(choose(&f), Some(Plan::Pillar));
        let archers = Facts { archers: 8, blocks: 10, retreat: Some(8), ..Facts::default() };
        assert_eq!(choose(&archers), None);
        assert!(score(&archers).iter().all(|p| p.0 != Plan::Pillar), "ten blocks do not make a box");
        assert_eq!(choose(&Facts { archers: 8, blocks: 30, retreat: Some(8), ..Facts::default() }), Some(Plan::Pillar));
    }

    #[test]
    fn lava_beats_the_pillar_against_melee_only_when_there_is_a_spot() {
        let f = Facts { melee: 5, blocks: 30, lava_spot: true, ..Facts::default() };
        assert_eq!(choose(&f), Some(Plan::Lava));
        assert_eq!(choose(&Facts { lava_spot: false, ..f }), Some(Plan::Pillar));
    }
}
