//! Deciding whether and how to go back for the things dropped at a death. Pure: the facts come
//! from the caller. Dropped items despawn after five minutes.

use super::safety::View;
use crate::nav::Cell;
use crate::world::BlockPos;

pub const DESPAWN_SECS: u64 = 300;
/// Seconds kept in hand for picking up and for the walk being slower than planned.
const MARGIN: u64 = 20;
/// Blocks per second a careful walk makes.
const PACE: f64 = 4.0;
/// The lowest block of the world (1.21).
const VOID_Y: i32 = -64;

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Go,
    /// Leave the drops; plan again from what is carried.
    GiveUp(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub struct Facts {
    /// Seconds since the death.
    pub age: u64,
    pub distance: f64,
    /// Blocks of height between the bot and the death place: digging and climbing are slow.
    pub depth: u32,
    pub night: bool,
    pub health: f32,
    /// Hostile mobs seen near the death place.
    pub hostiles_near: u32,
    /// The bot carries a weapon again.
    pub armed: bool,
}

/// The drops are out of reach for good: in lava, or falling into the void.
pub fn drops_lost(view: &View, at: Cell) -> Option<&'static str> {
    if at.1 < VOID_Y {
        return Some("the drops fell into the void");
    }
    let at = BlockPos::new(at.0, at.1, at.2);
    let lava = |y: i32| view(BlockPos::new(at.x, y, at.z)) == Some("lava");
    if lava(at.y) || lava(at.y - 1) {
        return Some("the drops are in lava");
    }
    // nothing but air below all the way down: they fell out of the world
    let hollow = (VOID_Y..at.y).all(|y| view(BlockPos::new(at.x, y, at.z)).is_some_and(super::ground::passable));
    hollow.then_some("the drops fell into the void")
}

pub fn decide(f: &Facts) -> Verdict {
    // a way down or up costs about three blocks of walking per block of height
    let walk = ((f.distance + 3.0 * f64::from(f.depth)) / PACE) as u64;
    if f.age + walk + MARGIN >= DESPAWN_SECS {
        return Verdict::GiveUp("the drops will be gone before the bot is there");
    }
    if f.hostiles_near >= 3 && !f.armed {
        return Verdict::GiveUp("too many mobs at the death place for an unarmed bot");
    }
    if f.health < 8.0 {
        return Verdict::GiveUp("too hurt to go back");
    }
    if f.night && !f.armed && f.distance > 60.0 {
        return Verdict::GiveUp("a long walk in the dark without a weapon");
    }
    Verdict::Go
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts { age: 10, distance: 40.0, depth: 0, night: false, health: 20.0, hostiles_near: 0, armed: false }
    }

    #[test]
    fn an_easy_way_back_is_taken() {
        assert_eq!(decide(&facts()), Verdict::Go);
    }

    #[test]
    fn the_timer_decides_for_far_drops() {
        assert_eq!(decide(&Facts { age: 200, distance: 400.0, ..facts() }), Verdict::GiveUp("the drops will be gone before the bot is there"));
        assert_eq!(decide(&Facts { age: 200, distance: 100.0, ..facts() }), Verdict::Go);
        assert!(matches!(decide(&Facts { age: 300, ..facts() }), Verdict::GiveUp(_)));
    }

    #[test]
    fn a_deep_death_place_takes_longer_to_reach() {
        assert_eq!(decide(&Facts { age: 200, distance: 200.0, depth: 0, ..facts() }), Verdict::Go);
        assert!(matches!(decide(&Facts { age: 200, distance: 200.0, depth: 40, ..facts() }), Verdict::GiveUp(_)));
    }

    #[test]
    fn night_and_mobs_hold_an_unarmed_bot_back() {
        assert!(matches!(decide(&Facts { night: true, distance: 80.0, ..facts() }), Verdict::GiveUp(_)));
        assert_eq!(decide(&Facts { night: true, distance: 80.0, armed: true, ..facts() }), Verdict::Go);
        assert!(matches!(decide(&Facts { hostiles_near: 3, ..facts() }), Verdict::GiveUp(_)));
        assert!(matches!(decide(&Facts { health: 4.0, ..facts() }), Verdict::GiveUp(_)));
    }

    #[test]
    fn lava_and_void_lose_the_drops() {
        let lava = |p: BlockPos| Some(if p.y == 10 { "lava" } else { "stone" });
        assert_eq!(drops_lost(&lava, (0, 11, 0)), Some("the drops are in lava"));
        assert!(drops_lost(&lava, (0, 30, 0)).is_none());
        let hole = |_: BlockPos| Some("air");
        assert!(drops_lost(&hole, (0, 5, 0)).is_some());
        assert!(drops_lost(&|_| Some("stone"), (0, -70, 0)).is_some());
        let unloaded = |_: BlockPos| None;
        assert!(drops_lost(&unloaded, (0, 5, 0)).is_none());
    }
}
