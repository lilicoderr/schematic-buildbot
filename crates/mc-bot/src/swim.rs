//! Vanilla swimming, as far as the walker needs it: how fast a swimmer moves per tick (water
//! drag 0.8, 0.02 push, 0.04 up with jump), and the breath it spends below the surface.
//! The bot sends positions, so this model decides which positions to send.

/// Horizontal speed per tick when swimming at the surface without sprinting (about 2 blocks/s).
pub const SWIM_STEP: f64 = 0.098;
/// Rise per tick while holding jump in water (about 2.2 blocks/s up at best).
pub const RISE_STEP: f64 = 0.12;
/// Breath at the start (ticks); the bot must surface before it falls under [`SURFACE_AT`].
pub const AIR_MAX: i32 = 300;
pub const SURFACE_AT: i32 = 100;
const DRAG: f64 = 0.8;
const PUSH: f64 = 0.02;
const FLOAT_UP: f64 = 0.04;
const SINK: f64 = 0.02;

/// A swimmer's velocity (blocks per tick) and the vanilla update of it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Swimmer {
    pub vx: f64,
    pub vy: f64,
}

impl Swimmer {
    /// One tick: `forward` pushes along the heading, `jump` pushes up. Returns (distance
    /// forward, rise) moved in the tick.
    pub fn tick(&mut self, forward: bool, jump: bool) -> (f64, f64) {
        if forward {
            self.vx += PUSH;
        }
        let moved = self.vx;
        self.vx *= DRAG;
        let dy = self.vy;
        self.vy = (self.vy - SINK / 16.0) * DRAG;
        if jump {
            self.vy += FLOAT_UP;
        }
        (moved, dy)
    }
}

/// Ticks to swim `blocks` horizontally at the surface from rest.
pub fn ticks_to_swim(blocks: f64) -> u32 {
    let mut s = Swimmer::default();
    let (mut gone, mut n) = (0.0, 0);
    while gone < blocks && n < 100_000 {
        gone += s.tick(true, false).0;
        n += 1;
    }
    n
}

/// Breath of a swimmer: 300 ticks under water, refilled at the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Breath {
    pub air: i32,
}

impl Default for Breath {
    fn default() -> Self {
        Breath { air: AIR_MAX }
    }
}

impl Breath {
    /// `ticks` passed with the head under water (`under`) or in the air.
    pub fn pass(&mut self, under: bool, ticks: u32) {
        self.air = if under {
            self.air - ticks as i32
        } else {
            AIR_MAX
        };
    }
    /// Time to go up: less than [`SURFACE_AT`] ticks of breath left.
    pub fn low(&self) -> bool {
        self.air < SURFACE_AT
    }
    pub fn drowning(&self) -> bool {
        self.air < 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_swim_speed_is_about_two_blocks_a_second() {
        let mut s = Swimmer::default();
        let mut last = 0.0;
        for _ in 0..60 {
            last = s.tick(true, false).0;
        }
        assert!((last - SWIM_STEP).abs() < 0.005, "{last}");
        assert!((1.8..2.2).contains(&(last * 20.0)));
    }

    #[test]
    fn thirty_blocks_take_about_fifteen_seconds() {
        let t = ticks_to_swim(30.0);
        assert!((280..360).contains(&t), "{t}");
    }

    #[test]
    fn breath_runs_out_after_fifteen_seconds_under_and_refills_on_top() {
        let mut b = Breath::default();
        b.pass(true, 210);
        assert!(b.low() && !b.drowning());
        b.pass(true, 100);
        assert!(b.drowning());
        b.pass(false, 1);
        assert_eq!(b.air, AIR_MAX);
    }
}
