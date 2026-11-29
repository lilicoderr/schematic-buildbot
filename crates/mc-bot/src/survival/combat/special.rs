//! Per-mob tactics the generic fight does not cover, driven by the [`mobdata`] table: mobs that
//! are always fled (warden, raid ravagers unless strong), kept away from (guardians), fought from
//! under a roof (phantoms, enderman), and neutral mobs left alone until they turn on the bot.

use super::bowplay::type_id;
use super::escape::retreat_path;
use super::field::{at, Flood};
use super::grid::Grid;
use super::mobdata::{self, Tactic};
use super::mobs::Hostile;
use super::view::{Decision, View, Why};
use crate::nav::{cell_feet, feet_cell, Cell};

const PHANTOM: i32 = 76;
const ENDERMAN: i32 = 33;
const GHAST: i32 = 45;
const WITCH: i32 = 118;
const DROWNED: i32 = 27;
/// Mobs to flee from are noticed from this far.
const FLEE_SIGHT: f64 = 32.0;
const AVOID_SIGHT: f64 = 14.0;

/// Gear and health that make a ravager or brute a fair fight.
pub fn strong(v: &View) -> bool {
    v.me.weapon_damage >= 6.0 && v.me.armor_points >= 12 && v.me.health >= 16.0
}

/// Whether the generic fight may pick this mob as a target.
pub fn targetable(v: &View, m: &Hostile) -> bool {
    matches!(mobdata::engage(type_id(m), m.aggressive, strong(v)), Tactic::Melee | Tactic::Bow)
}

fn near<'a>(v: &'a View, tactic: Tactic, range: f64) -> Vec<&'a Hostile> {
    v.mobs
        .iter()
        .filter(|m| mobdata::profile(type_id(m)).is_some_and(|p| !p.neutral || m.aggressive))
        .filter(|m| mobdata::engage(type_id(m), m.aggressive, strong(v)) == tactic && v.feet.dist(m.pos) < range)
        .collect()
}

/// A walk to the nearest cell that has a solid block within `height` above it and is at least
/// `from_mob` blocks from every mob.
pub fn roofed_spot(grid: &dyn Grid, from: Cell, mobs: &[Hostile], height: i32, from_mob: f64) -> Option<Vec<Cell>> {
    let flood = Flood::run(grid, from, 12, &|_| true);
    let ok = |c: Cell| (2..=height).any(|d| at(grid, c, d).is_solid()) && mobs.iter().all(|m| cell_feet(c).dist(m.pos) >= from_mob);
    flood.order.iter().copied().find(|&c| ok(c)).map(|c| flood.path(c))
}

pub fn roofed(grid: &dyn Grid, c: Cell, height: i32) -> bool {
    (2..=height).any(|d| at(grid, c, d).is_solid())
}

pub fn decide_special(v: &View) -> Option<Decision> {
    let from = feet_cell(v.feet);
    // never fought: the warden always, a ravager or brute without the gear for it
    let fled = near(v, Tactic::Flee, FLEE_SIGHT);
    if !fled.is_empty() {
        let owned: Vec<Hostile> = fled.iter().map(|m| (*m).clone()).collect();
        if let Some(path) = retreat_path(v.grid, from, &owned, 24) {
            return Some(Decision::Move { path, face: None, sprint: true, why: Why::Flee });
        }
    }
    // guardians and the like: out of their range, they are not worth a fight
    let avoid: Vec<Hostile> = near(v, Tactic::Avoid, AVOID_SIGHT).into_iter().cloned().collect();
    if !avoid.is_empty() {
        if let Some(path) = retreat_path(v.grid, from, &avoid, 12) {
            return Some(Decision::Move { path, face: None, sprint: false, why: Why::Flee });
        }
    }
    // an angry enderman cannot fit under a two-high ceiling
    if let Some(e) = v.mobs.iter().find(|m| type_id(m) == ENDERMAN && m.aggressive && v.feet.dist(m.pos) < 16.0) {
        if !roofed(v.grid, from, 2) {
            if let Some(path) = roofed_spot(v.grid, from, std::slice::from_ref(e), 2, 3.0).filter(|p| p.len() > 1) {
                return Some(Decision::Move { path, face: None, sprint: true, why: Why::TakeSpot });
            }
        }
    }
    // a witch is killed fast: sprint at it, it throws potions from afar
    if let Some(w) = v.mobs.iter().filter(|m| type_id(m) == WITCH && v.feet.dist(m.pos) < 14.0).min_by(|a, b| v.feet.dist(a.pos).total_cmp(&v.feet.dist(b.pos))) {
        if !v.bow.in_hand && v.feet.dist(w.pos) > 2.5 {
            if let Some(path) = super::position::approach(v, w).filter(|p| p.len() > 1) {
                return Some(Decision::Move { path, face: Some(w.center()), sprint: false, why: Why::Approach });
            }
        }
    }
    // a drowned may throw a trident: shield up while it is at range, then fight it up close
    if v.me.shield {
        if let Some(d) = v.mobs.iter().find(|m| type_id(m) == DROWNED && (5.0..16.0).contains(&v.feet.dist(m.pos)) && !v.bow.in_hand) {
            return Some(Decision::Block { face: d.center(), path: Vec::new() });
        }
    }
    // phantoms dive from above: fight them under a roof
    if v.mobs.iter().any(|m| type_id(m) == PHANTOM && v.feet.dist(m.pos) < 24.0) && !roofed(v.grid, from, 6) {
        if let Some(path) = roofed_spot(v.grid, from, &[], 6, 0.0).filter(|p| p.len() > 1) {
            return Some(Decision::Move { path, face: None, sprint: true, why: Why::Cover });
        }
        if v.blocks >= super::survive::WALL_IN_BLOCKS {
            return Some(Decision::WallIn);
        }
    }
    // a ghast with no bow in hand cannot be fought: leave its sight
    if !v.bow.have && v.mobs.iter().any(|m| type_id(m) == GHAST && v.feet.dist(m.pos) < 64.0) {
        let ghasts: Vec<Hostile> = v.mobs.iter().filter(|m| type_id(m) == GHAST).cloned().collect();
        if let Some(path) = retreat_path(v.grid, from, &ghasts, 16) {
            return Some(Decision::Move { path, face: None, sprint: true, why: Why::Flee });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::{Kind, TestGrid};
    use crate::survival::combat::threat::Strength;
    use crate::survival::combat::view::Bow;
    use crate::world::Vec3;

    const IRON: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 };

    fn view<'a>(g: &'a TestGrid, mobs: &'a [Hostile], bow: Bow, blocks: i32) -> View<'a> {
        View { grid: g, feet: Vec3::new(0.5, 64.0, 0.5), mobs, bystanders: &[], projectiles: &[], me: IRON, since_swing: 100, charge: 13, sweeping: true, has_food: false, blocks, bow, wear: Default::default(), eating: 0 }
    }

    fn mob(id: i32, t: i32, x: f64) -> Hostile {
        Hostile::new(id, t, Vec3::new(x, 64.0, 0.5)).unwrap()
    }

    #[test]
    fn the_warden_is_always_fled_even_in_full_gear() {
        let g = TestGrid::flat(64);
        let m = [mob(1, 116, 8.5)];
        let d = decide_special(&view(&g, &m, Bow::default(), 32));
        assert!(matches!(d, Some(Decision::Move { why: Why::Flee, .. })), "{d:?}");
    }

    #[test]
    fn an_unprovoked_enderman_or_piglin_is_left_alone() {
        let g = TestGrid::flat(64);
        for t in [33, 78, 127] {
            let m = [mob(1, t, 6.5)];
            let v = view(&g, &m, Bow::default(), 32);
            assert!(decide_special(&v).is_none(), "{t}");
            assert!(!targetable(&v, &m[0]), "{t}");
        }
    }

    #[test]
    fn a_guardian_is_walked_away_from() {
        let g = TestGrid::flat(64);
        let m = [mob(1, 50, 5.5)];
        assert!(matches!(decide_special(&view(&g, &m, Bow::default(), 0)), Some(Decision::Move { .. })));
    }

    #[test]
    fn phantoms_send_the_bot_under_a_roof() {
        let mut g = TestGrid::flat(64);
        g.fill((4, 66, -2), (8, 66, 2), Kind::Solid);
        let m = [mob(1, 76, 10.5)];
        let d = decide_special(&view(&g, &m, Bow::default(), 0));
        match d {
            Some(Decision::Move { path, .. }) => assert!(roofed(&g, *path.last().unwrap(), 6)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_witch_is_closed_in_on_and_a_far_drowned_is_blocked() {
        let g = TestGrid::flat(64);
        let w = [mob(1, 118, 10.5)];
        assert!(matches!(decide_special(&view(&g, &w, Bow::default(), 0)), Some(Decision::Move { why: Why::Approach, .. })));
        let d = [mob(1, 27, 9.5)];
        assert!(matches!(decide_special(&view(&g, &d, Bow::default(), 0)), Some(Decision::Block { .. })));
    }

    #[test]
    fn a_ghast_without_a_bow_is_left_behind() {
        let g = TestGrid::flat(64);
        let m = [mob(1, 45, 20.5)];
        assert!(decide_special(&view(&g, &m, Bow::default(), 0)).is_some());
        let bow = Bow { have: true, arrows: 10, ..Default::default() };
        assert!(decide_special(&view(&g, &m, bow, 0)).is_none());
    }
}
