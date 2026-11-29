//! A barrier whose waiters keep working. A bot that only blocks reads no packets, so it answers
//! no keepalive and the server removes it after about 30 seconds.
//!
//! No wait is unbounded: every waiter can give up, and a gate somebody gave up on (or abandoned
//! because a bot's thread died) lets everybody through with `false`.

use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Debug, Default, Clone, Copy)]
struct Round {
    arrived: usize,
    finished: u64,
    abandoned: bool,
}

pub struct Gate {
    threads: usize,
    state: Mutex<Round>,
}

impl Gate {
    pub fn new(threads: usize) -> Self {
        Gate { threads, state: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Round> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Somebody can not be waited for any more: release all waiters, now and later.
    pub fn abandon(&self) {
        self.lock().abandoned = true;
    }

    /// Wait until all threads are here (`true`). `meanwhile` runs again and again until then; it
    /// must take a short while (read packets, or sleep) and returns `false` to give up, which
    /// abandons the gate. `false`: the gate is abandoned.
    pub fn wait(&self, meanwhile: &mut dyn FnMut() -> bool) -> bool {
        let round = {
            let mut s = self.lock();
            if s.abandoned {
                return false;
            }
            s.arrived += 1;
            if s.arrived == self.threads {
                (s.arrived, s.finished) = (0, s.finished + 1);
                return true;
            }
            s.finished
        };
        loop {
            let now = *self.lock();
            if now.finished != round {
                return true;
            }
            if now.abandoned {
                return false;
            }
            if !meanwhile() {
                let mut s = self.lock();
                // the last one may have arrived just now
                if s.finished != round {
                    return true;
                }
                s.abandoned = true;
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watchdog::watchdog;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn nap() -> bool {
        std::thread::sleep(Duration::from_millis(1));
        true
    }

    #[test]
    fn a_waiter_keeps_working_until_the_last_one_arrives_in_every_round() {
        let _bound = watchdog(60);
        let (gate, ticks) = (Gate::new(2), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..3 {
                    assert!(gate.wait(&mut || {
                        ticks.fetch_add(1, Ordering::SeqCst);
                        nap()
                    }));
                }
            });
            for round in 1..=3 {
                // arrive only after the other has demonstrably kept working
                while ticks.load(Ordering::SeqCst) < round * 5 {
                    nap();
                }
                assert!(gate.wait(&mut nap));
            }
        });
        assert!(ticks.load(Ordering::SeqCst) >= 15);
    }

    #[test]
    fn a_missing_thread_blocks_nobody_for_ever() {
        let _bound = watchdog(60);
        let gate = Gate::new(2);
        let mut left = 5;
        assert!(!gate.wait(&mut || {
            left -= 1;
            left > 0
        }));
        assert!(!gate.wait(&mut nap), "an abandoned gate holds nobody");
        let other = Gate::new(2);
        std::thread::scope(|scope| {
            let waiter = scope.spawn(|| other.wait(&mut nap));
            std::thread::sleep(Duration::from_millis(20));
            other.abandon();
            assert_eq!(waiter.join().ok(), Some(false));
        });
    }
}
