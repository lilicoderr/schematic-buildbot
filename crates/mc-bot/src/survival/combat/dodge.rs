//! Arrows: dodge them by walking out of their line when there is time, block them with the
//! shield only just before they land, otherwise take the hit. Pure timing decisions.

use super::mobs::{BOW_DRAW_TICKS, SHIELD_WARMUP_TICKS};

/// Blocks per tick an arrow flies.
pub const ARROW_SPEED: f64 = 1.6;
/// The shield goes up this many ticks before the landing: its warm-up plus a little slack.
pub const RAISE_LEAD: i32 = SHIELD_WARMUP_TICKS + 3;
/// Ticks the shield stays up after the landing: none. It drops at once unless the next arrow
/// is predicted within the raise delay (then it is simply not lowered).
pub const HOLD_AFTER: i32 = 0;
/// Ticks of sideways walking that clear the arrow's line (about a block).
pub const DODGE_TICKS: i32 = 5;

pub fn flight_ticks(dist: f64) -> i32 {
    (dist / ARROW_SPEED).ceil() as i32
}

/// Ticks until the arrow of an archer that has drawn for `draw_ticks` lands `dist` blocks away.
pub fn arrival(draw_ticks: i32, dist: f64) -> i32 {
    (BOW_DRAW_TICKS - draw_ticks).max(0) + flight_ticks(dist)
}

/// An arrow that is coming: ticks until it lands, and ticks of flight left once it is loosed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrow {
    pub arrival: i32,
    pub flight: i32,
}

impl Arrow {
    pub fn loosed(&self) -> bool {
        self.arrival <= self.flight
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evade {
    /// Nothing to do yet: fight on without the shield.
    Wait,
    /// Walk out of the arrow's line.
    Dodge,
    /// Raise (or keep) the shield.
    Block,
    /// Neither works.
    Take,
}

/// A lone loosed arrow with time left and room to the side is walked out of; several arrows,
/// no room or too little time are blocked, and only the shield being unavailable lets one land.
pub fn dodge_or_block(arrows: &[Arrow], side_free: bool, shield: bool) -> Evade {
    let Some(soonest) = arrows.iter().map(|a| a.arrival).min() else { return Evade::Wait };
    if let [one] = arrows {
        if side_free && one.flight >= DODGE_TICKS {
            return if one.loosed() { Evade::Dodge } else { Evade::Wait };
        }
    }
    match (soonest <= RAISE_LEAD, shield) {
        (false, _) => Evade::Wait,
        (true, true) => Evade::Block,
        (true, false) => Evade::Take,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOSED: Arrow = Arrow { arrival: 8, flight: 8 };

    #[test]
    fn a_lone_arrow_with_room_is_walked_out_of() {
        assert_eq!(dodge_or_block(&[LOOSED], true, true), Evade::Dodge);
        // not loosed yet: nothing moves, nothing is raised
        assert_eq!(dodge_or_block(&[Arrow { arrival: 20, flight: 8 }], true, true), Evade::Wait);
    }

    #[test]
    fn crowds_and_tight_places_are_blocked() {
        assert_eq!(dodge_or_block(&[LOOSED, Arrow { arrival: 6, flight: 9 }], true, true), Evade::Block);
        assert_eq!(dodge_or_block(&[Arrow { arrival: 7, flight: 7 }], false, true), Evade::Block);
        // too late to walk out of it
        assert_eq!(dodge_or_block(&[Arrow { arrival: 3, flight: 3 }], true, true), Evade::Block);
    }

    #[test]
    fn the_shield_waits_for_the_last_moment_and_may_be_missing() {
        assert_eq!(dodge_or_block(&[Arrow { arrival: 15, flight: 3 }], true, true), Evade::Wait);
        assert_eq!(dodge_or_block(&[Arrow { arrival: RAISE_LEAD, flight: 3 }], false, true), Evade::Block);
        assert_eq!(dodge_or_block(&[Arrow { arrival: 2, flight: 2 }], false, false), Evade::Take);
        assert_eq!(dodge_or_block(&[], true, true), Evade::Wait);
    }

    #[test]
    fn arrival_counts_the_draw_and_the_flight() {
        assert_eq!(arrival(0, 16.0), BOW_DRAW_TICKS + 10);
        assert_eq!(arrival(BOW_DRAW_TICKS, 3.2), 2);
    }
}
