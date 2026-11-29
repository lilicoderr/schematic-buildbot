//! A barrier whose waiters keep working. A bot that only blocks reads no packets, so it answers
//! no keepalive and the server removes it after about 30 seconds.

use std::sync::{Mutex, PoisonError};

pub struct Gate {
    threads: usize,
    /// (arrived in this round, rounds finished)
    state: Mutex<(usize, u64)>,
}

impl Gate {
    pub fn new(threads: usize) -> Self {
        Gate { threads, state: Mutex::new((0, 0)) }
    }

    /// Wait until all threads are here. `meanwhile` runs again and again until then; it must take
    /// a short while (read packets, or sleep).
    pub fn wait(&self, meanwhile: &mut dyn FnMut()) {
        let round = {
            let mut s = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let round = s.1;
            s.0 += 1;
            if s.0 == self.threads {
                *s = (0, round + 1);
                return;
            }
            round
        };
        while self.state.lock().unwrap_or_else(PoisonError::into_inner).1 == round {
            meanwhile();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn a_waiter_keeps_working_until_the_last_one_arrives_in_every_round() {
        let (gate, ticks) = (Gate::new(2), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..3 {
                    gate.wait(&mut || {
                        ticks.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(1));
                    });
                }
            });
            for round in 1..=3 {
                // arrive only after the other has demonstrably kept working
                while ticks.load(Ordering::SeqCst) < round * 5 {
                    std::thread::sleep(Duration::from_millis(1));
                }
                gate.wait(&mut || std::thread::sleep(Duration::from_millis(1)));
            }
        });
        assert!(ticks.load(Ordering::SeqCst) >= 15);
    }
}
