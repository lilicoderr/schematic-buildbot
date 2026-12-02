//! One-on-one with a single archer (skeleton, stray): walk in behind a raised shield, swing at
//! full charge once in reach, and raise the shield again after each swing. The shield stops the
//! arrows while it faces the archer (a shield covers the front 180 degrees and needs its 5-tick
//! raise delay: fact sheet section 8). Everything else (more mobs, other kinds) is left to the
//! tactics in tactics.rs.

use super::deadend::is_dead_end;
use super::field::standable;
use super::mobs::{Hostile, MobKind};
use super::position::approach;
use super::sight::{hit_point, mob_sees};
use super::view::{Decision, View, Why};
use crate::nav::{feet_cell, Cell};
use crate::world::{BlockPos, Vec3};

/// A lone archer inside this distance is the whole fight.
const SCOPE: f64 = 24.0;
/// Stray (`mobdata` type id 102) is an archer too.
const STRAY: i32 = 102;
/// The shield goes up once the draw is this many ticks old: the arrow flies at 20 and the shield
/// needs 5 ticks to block (the same count as shelter.rs).
const RAISE_AT: i32 = 12;
/// A swing lowers the shield for a few ticks: it is only struck while the archer reloads or its
/// draw is younger than this (the arrow flies at 20).
const STRIKE_BEFORE: i32 = 8;
/// Below this health a bot with food eats first (see tactics.rs).
const EAT_BELOW: f32 = 10.0;
/// Where a straight walk at the archer stops, short of it.
const STOP_SHORT: f64 = 1.6;

fn archer(m: &Hostile) -> bool {
    m.kind() == MobKind::Skeleton || m.kind() == MobKind::Other(STRAY)
}

/// A straight walk at the archer, stopping short of it: used when no route to a reaching cell is
/// found (the archer strafes between the cells the route was planned to).
fn toward(v: &View, m: &Hostile) -> Vec<Cell> {
    let (dx, dz) = (m.pos.x - v.feet.x, m.pos.z - v.feet.z);
    let len = dx.hypot(dz);
    if len < STOP_SHORT + 0.6 {
        return Vec::new();
    }
    let goal = Vec3::new(m.pos.x - dx / len * STOP_SHORT, v.feet.y, m.pos.z - dz / len * STOP_SHORT);
    let (from, to) = (feet_cell(v.feet), feet_cell(goal));
    if from == to || !standable(v.grid, to) {
        Vec::new()
    } else {
        vec![from, to]
    }
}

/// Open ground: no solid block within two cells of the bot, at feet and head height.
fn open_ground(v: &View) -> bool {
    let (x, y, z) = feet_cell(v.feet);
    (-2..=2).all(|dx| {
        (-2..=2).all(|dz| {
            (0..=1).all(|dy| {
                let k = v.grid.kind(BlockPos::new(x + dx, y + dy, z + dz));
                !k.is_solid() || (dx == 0 && dz == 0 && dy == 0)
            })
        })
    })
}

/// The duel's decision, or `None` when the fight is not one archer against the bot.
pub fn step(v: &View) -> Option<Decision> {
    // the duel needs the sword and the shield: without them the dodging tactics stay in charge
    if !v.me.shield || !v.sweeping {
        return None;
    }
    // a bow in the kit keeps the bow tactics, and a hurt bot with food keeps the meal rules
    if v.bow.have || (v.has_food && v.me.health < EAT_BELOW) {
        return None;
    }
    // inside a dead end or any walls the duel has no way in or out: the tactics there decide
    if is_dead_end(v.grid, feet_cell(v.feet)) || !open_ground(v) {
        return None;
    }
    let near: Vec<&Hostile> = v.mobs.iter().filter(|m| v.feet.dist(m.pos) < SCOPE).collect();
    let [m] = near.as_slice() else { return None };
    // only an archer that can see the bot is duelled: behind terrain the tactics hide first
    if !archer(m) || !mob_sees(v.grid, m, v.feet) {
        return None;
    }
    let face = m.center();
    // an arrow still in the air keeps the shield up until it lands
    let shot_in_air = v.projectiles.iter().any(|p| p.pos.dist(v.feet) < 20.0);
    if let Some(aim) = hit_point(v.grid, v.feet, m) {
        // in reach: swing at full charge when the archer is not about to loose, else hold the
        // shield up toward it
        let safe = (!m.drawing || m.draw_ticks < STRIKE_BEFORE) && !shot_in_air;
        if v.charged() && safe {
            return Some(Decision::Strike { id: m.id(), aim, sprint: false, path: Vec::new() });
        }
        // nothing to block while it reloads: the shield comes down and the sword charges
        if !m.drawing && !shot_in_air {
            return Some(Decision::Hold { face });
        }
        return Some(Decision::Block { face, path: Vec::new() });
    }
    let mut path = approach(v, m).unwrap_or_default();
    if path.len() <= 1 {
        path = toward(v, m);
    }
    if shot_in_air || (m.drawing && m.draw_ticks >= RAISE_AT) {
        // an arrow is nearly drawn (it flies at 20 ticks, the shield needs 5): the shield goes up
        // and the walk is slow behind it
        return Some(Decision::Block { face, path });
    }
    if path.len() <= 1 {
        // no route: stand with the shield down (nothing is coming yet)
        return Some(Decision::Hold { face });
    }
    // between shots (the reload is about 40 ticks): the shield comes down and the gap is run
    Some(Decision::Move { path, face: None, sprint: true, why: Why::Approach })
}

#[cfg(test)]
mod tests {
    use super::super::grid::TestGrid;
    use super::super::threat::Strength;
    use super::super::view::{Decision, View};
    use super::*;

    const IRON: Strength = Strength { weapon_damage: 4.0, armor_points: 0, shield: true, health: 20.0, food: 20 };

    fn view<'a>(grid: &'a TestGrid, mobs: &'a [Hostile], charged: bool) -> View<'a> {
        let feet = Vec3::new(0.5, 64.0, 0.5);
        let since_swing = if charged { 20 } else { 0 };
        View { grid, feet, mobs, bystanders: &[], projectiles: &[], me: IRON, since_swing, charge: 13, sweeping: true, has_food: false, blocks: 0, bow: Default::default(), wear: Default::default(), eating: 0 }
    }

    fn skeleton(x: f64, z: f64) -> Hostile {
        Hostile::new(1, 102, Vec3::new(x, 64.0, z)).unwrap()
    }

    #[test]
    fn a_lone_skeleton_in_reach_is_struck_at_full_charge_and_guarded_otherwise() {
        let g = TestGrid::flat(64);
        let mobs = [skeleton(2.5, 0.5)];
        assert!(matches!(step(&view(&g, &mobs, true)), Some(Decision::Strike { id: 1, .. })));
        let mut bare = view(&g, &mobs, true);
        bare.me.shield = false;
        assert!(step(&bare).is_none(), "no shield: not the duel");
        // reloading and out of sight of a shot: the shield comes down while the sword charges
        assert!(matches!(step(&view(&g, &mobs, false)), Some(Decision::Hold { .. })));
        // an arrow is drawn: the shield is up while the sword is still charging
        let mut drawn = skeleton(2.5, 0.5);
        drawn.drawing = true;
        drawn.draw_ticks = RAISE_AT;
        assert!(matches!(step(&view(&g, &[drawn], false)), Some(Decision::Block { .. })));
    }

    #[test]
    fn a_far_skeleton_is_approached_with_the_shield_up_only_while_it_draws() {
        let g = TestGrid::flat(64);
        let mut mobs = [skeleton(9.5, 0.5)];
        // between shots: the gap is run with the shield down
        match step(&view(&g, &mobs, true)) {
            Some(Decision::Move { path, sprint: true, why: Why::Approach, .. }) => assert!(path.len() > 1, "runs in"),
            other => panic!("{other:?}"),
        }
        // nearly drawn: the shield goes up while it walks in
        mobs[0].drawing = true;
        mobs[0].draw_ticks = RAISE_AT;
        match step(&view(&g, &mobs, true)) {
            Some(Decision::Block { path, .. }) => assert!(path.len() > 1, "walks in behind the shield"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn more_than_one_mob_is_left_to_the_tactics() {
        let g = TestGrid::flat(64);
        let mobs = [skeleton(9.5, 0.5), skeleton(-6.5, 0.5)];
        assert!(step(&view(&g, &mobs, true)).is_none());
        let zombie = [Hostile::new(2, 124, Vec3::new(9.5, 64.0, 0.5)).unwrap()];
        assert!(step(&view(&g, &zombie, true)).is_none());
    }
}
