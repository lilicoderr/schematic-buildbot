//! The game tick clock: the one place that says how long a game tick takes on the bot's side.
//!
//! The server runs 20 ticks per second unless it is sped up (`/tick rate N`). The bot must keep
//! the same clock: its packet cadence, its waits for digging, eating and shield timing, and its
//! movement ages all follow one rate, set once at start by `--tick-rate N`. Waits written for 20
//! ticks per second (the base rate) are scaled by [`game_wait`]; counts of game ticks (charge,
//! draw, fuse) need no scale because they are already ticks. Network timeouts and reconnects are
//! wall-clock and are never scaled.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// The vanilla rate, the one every wait in the code was written for.
pub const BASE_RATE: u32 = 20;
/// The fastest rate the bot runs at (five times the vanilla speed).
pub const MAX_RATE: u32 = 100;

static RATE: AtomicU32 = AtomicU32::new(BASE_RATE);

/// Sets the rate of the run (ticks per second, 1 to [`MAX_RATE`]). Only at start, before the bot
/// joins: the server must be set to the same rate.
pub fn set_rate(rate: u32) -> Result<(), String> {
    if !(1..=MAX_RATE).contains(&rate) {
        return Err(format!("--tick-rate: 1 to {MAX_RATE} ticks per second, not {rate}"));
    }
    RATE.store(rate, Ordering::SeqCst);
    Ok(())
}

/// The rate of this run (ticks per second).
pub fn rate() -> u32 {
    RATE.load(Ordering::SeqCst)
}

/// The length of one game tick at `rate` ticks per second.
pub fn tick_for(rate: u32) -> Duration {
    Duration::from_micros(1_000_000 / u64::from(rate.max(1)))
}

/// The length of one game tick in this run.
pub fn tick() -> Duration {
    tick_for(rate())
}

/// One game tick in whole milliseconds (rounded down: 16 ms at 60 ticks per second).
pub fn tick_ms() -> u64 {
    tick().as_millis() as u64
}

/// A wait written for the vanilla 20 ticks per second, scaled to `rate`: at 40 ticks per second
/// the same game time takes half the wall time.
pub fn scale_for(rate: u32, wait: Duration) -> Duration {
    let micros = wait.as_micros() * u128::from(BASE_RATE) / u128::from(rate.max(1));
    Duration::from_micros(micros as u64)
}

/// [`scale_for`] at this run's rate.
pub fn game_wait(wait: Duration) -> Duration {
    scale_for(rate(), wait)
}

/// The game time (seconds) that `elapsed` wall time is at `rate`: a run at 40 ticks per second
/// reaches 2 game seconds in each wall second.
pub fn game_secs_for(rate: u32, elapsed: Duration) -> f64 {
    elapsed.as_secs_f64() * f64::from(rate.max(1)) / f64::from(BASE_RATE)
}

/// [`game_secs_for`] at this run's rate (for the log clock and the time bound).
pub fn game_secs(elapsed: Duration) -> f64 {
    game_secs_for(rate(), elapsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vanilla_rate_is_fifty_milliseconds_a_tick() {
        assert_eq!(tick_for(BASE_RATE), Duration::from_millis(50));
        assert_eq!(tick_for(40), Duration::from_millis(25));
        assert_eq!(tick_for(100), Duration::from_millis(10));
    }

    #[test]
    fn a_wait_written_for_twenty_ticks_is_half_as_long_at_forty() {
        assert_eq!(scale_for(20, Duration::from_millis(2000)), Duration::from_millis(2000));
        assert_eq!(scale_for(40, Duration::from_millis(2000)), Duration::from_millis(1000));
        assert_eq!(scale_for(100, Duration::from_millis(50)), Duration::from_millis(10));
    }

    #[test]
    fn game_time_runs_faster_than_the_wall_clock_at_a_higher_rate() {
        assert!((game_secs_for(20, Duration::from_secs(60)) - 60.0).abs() < 1e-9);
        assert!((game_secs_for(40, Duration::from_secs(60)) - 120.0).abs() < 1e-9);
    }

    #[test]
    fn only_one_to_one_hundred_is_accepted_and_the_default_is_twenty() {
        assert_eq!(BASE_RATE, 20);
        assert!(set_rate(0).is_err());
        assert!(set_rate(MAX_RATE + 1).is_err());
    }
}
