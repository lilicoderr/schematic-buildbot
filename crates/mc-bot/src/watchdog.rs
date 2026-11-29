//! A hard time bound for tests that drive mock servers or bot loops. If the guard is still alive
//! after the limit the whole test process ends with a failure, so a hang can never run for long,
//! also under a plain `cargo test`, which has no time limit of its own.

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

/// Disarms the bound when dropped (also when the test panics).
#[must_use = "bind it to a name: `let _bound = watchdog(..)`"]
pub struct Watchdog(#[allow(dead_code)] Sender<()>);

pub fn watchdog(seconds: u64) -> Watchdog {
    let test = std::thread::current().name().unwrap_or("?").to_string();
    arm(Duration::from_secs(seconds), move || {
        eprintln!("test {test} exceeded its hard bound of {seconds} s: aborting");
        std::process::exit(124);
    })
}

fn arm(limit: Duration, expired: impl FnOnce() + Send + 'static) -> Watchdog {
    let (alive, gone) = channel();
    std::thread::spawn(move || {
        if gone.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
            expired();
        }
    });
    Watchdog(alive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_only_while_the_guard_is_alive() {
        let (tx, rx) = channel();
        let early = tx.clone();
        let _kept = arm(Duration::from_millis(20), move || tx.send("kept").unwrap());
        drop(arm(Duration::from_millis(20), move || early.send("dropped").unwrap()));
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok("kept"));
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }
}
