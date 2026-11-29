//! Arrows: blocked with the shield, raised only just before they land. Pure timing decisions.

use super::mobs::{BOW_DRAW_TICKS, SHIELD_WARMUP_TICKS};

/// Blocks per tick an arrow flies.
pub const ARROW_SPEED: f64 = 1.6;
/// The shield goes up this many ticks before the landing: its warm-up plus a little slack.
pub const RAISE_LEAD: i32 = SHIELD_WARMUP_TICKS + 3;
/// Ticks the shield stays up after the landing, for the next arrow.
pub const HOLD_AFTER: i32 = 6;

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
    /// Raise (or keep) the shield.
    Block,
    /// Neither works.
    Take,
}

/// The shield goes up when the soonest arrow is within `RAISE_LEAD` ticks; with no shield the
/// hit is taken.
pub fn dodge_or_block(arrows: &[Arrow], shield: bool) -> Evade {
    let Some(soonest) = arrows.iter().map(|a| a.arrival).min() else { return Evade::Wait };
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
    fn every_arrow_is_blocked_only_just_before_it_lands() {
        assert_eq!(dodge_or_block(&[Arrow { arrival: RAISE_LEAD + 1, flight: 8 }], true), Evade::Wait);
        assert_eq!(dodge_or_block(&[Arrow { arrival: RAISE_LEAD, flight: 8 }], true), Evade::Block);
        assert_eq!(dodge_or_block(&[LOOSED, Arrow { arrival: 6, flight: 9 }], true), Evade::Block);
        assert_eq!(dodge_or_block(&[Arrow { arrival: 15, flight: 3 }], true), Evade::Wait);
    }

    #[test]
    fn without_a_shield_the_hit_is_taken() {
        assert_eq!(dodge_or_block(&[Arrow { arrival: 2, flight: 2 }], false), Evade::Take);
        assert_eq!(dodge_or_block(&[], true), Evade::Wait);
    }

    #[test]
    fn arrival_counts_the_draw_and_the_flight() {
        assert_eq!(arrival(0, 16.0), BOW_DRAW_TICKS + 10);
        assert_eq!(arrival(BOW_DRAW_TICKS, 3.2), 2);
    }
}
