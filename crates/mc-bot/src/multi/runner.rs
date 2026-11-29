//! Runs a cooperative plan: one connection per bot, one thread per bot, gates between the
//! phases, a progress file per part, and a shared stop flag so that when one bot fails every
//! other bot stops at its next packet (the build is then resumed by running it again).

use super::gate::Gate;
use super::{placed_by, MultiPlan};
use crate::exec::Report;
use crate::exec_repair::Offset;
use crate::survey::{Area, Survey};
use crate::version::Version;
use crate::world::BlockPos;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "runner_bot.rs"]
mod runner_bot;

pub struct Config {
    pub server: String,
    /// One name per bot.
    pub names: Vec<String>,
    pub version: &'static Version,
    pub delay: Duration,
    pub walk: bool,
    pub wait_creative: Duration,
    pub state_dir: PathBuf,
    /// World position of the blueprint's (0,0,0) corner; default: beside where bot 0 joins.
    pub origin: Option<(i32, i32, i32)>,
    /// Forget what is saved in `state_dir`, but only once the site survey lets the build start.
    pub fresh: bool,
    /// Build even when the survey finds the site occupied.
    pub force: bool,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub elapsed: Duration,
    /// (phase, bot, report) of every part that ran.
    pub reports: Vec<(usize, usize, Report)>,
    /// First failure of each bot that failed.
    pub errors: Vec<(usize, String)>,
    /// Why the build was not started (the site survey).
    pub refused: Option<String>,
}

impl Outcome {
    pub fn clean(&self) -> bool {
        self.errors.is_empty() && self.refused.is_none() && self.reports.iter().all(|(.., r)| r.missing.is_empty() && r.differs.is_empty())
    }
}

/// What every bot thread shares.
pub(crate) struct Shared<'a> {
    pub multi: &'a MultiPlan,
    pub cfg: &'a Config,
    pub stop: Arc<AtomicBool>,
    pub joined: Gate,
    pub offset_known: Gate,
    /// Every bot is at its place and has surveyed its strip.
    pub looked: Gate,
    /// The merged survey has been judged.
    pub judged: Gate,
    pub phase_end: Gate,
    /// When any bot last got somewhere: what bounds the waits at the gates.
    pub progress: Mutex<Instant>,
    /// When the stop flag was first seen by a waiting bot.
    pub stopping: Mutex<Option<Instant>>,
    /// What all parts need of the world, and what the bots have found there.
    pub area: Mutex<Option<Arc<Area>>>,
    pub found: Mutex<Survey>,
    /// Blocks beside the build that must never be broken.
    pub keep: Mutex<HashSet<BlockPos>>,
    pub offset: Mutex<Option<Offset>>,
    pub out: Mutex<Outcome>,
}

impl Shared<'_> {
    pub fn fail(&self, bot: usize, msg: String) {
        self.stop.store(true, Ordering::Relaxed);
        let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
        if !out.errors.iter().any(|(b, _)| *b == bot) {
            out.errors.push((bot, msg));
        }
    }

    pub fn gates(&self) -> [&Gate; 5] {
        [&self.joined, &self.offset_known, &self.looked, &self.judged, &self.phase_end]
    }

    pub fn moved_on(&self) {
        *self.progress.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn standing(&self, phase: usize) -> Vec<(BlockPos, String)> {
        self.multi.phases.iter().take(phase).flatten().flat_map(|p| placed_by(&p.plan)).collect()
    }
}

/// With the stop flag up every bot leaves its part at its next packet, so nobody needs longer.
const STOP_PATIENCE: Duration = Duration::from_secs(120);
/// No step by any bot for this long (beyond the creative-mode wait) is a hang.
const STALL_LIMIT: Duration = Duration::from_secs(900);

/// Why a waiting bot should give up, if it should: after a stop the others get
/// [`STOP_PATIENCE`] to arrive; without one, some bot has to keep making progress.
fn overdue(since_stop: Option<Duration>, since_progress: Duration, stall: Duration) -> Option<&'static str> {
    match since_stop {
        Some(t) => (t > STOP_PATIENCE).then_some("another bot did not stop in time"),
        None => (since_progress > stall).then_some("no bot has made progress for too long"),
    }
}

/// Releases the other bots if this thread unwinds.
struct PanicAlarm<'a, 'b>(&'a Shared<'b>);

impl Drop for PanicAlarm<'_, '_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.stop.store(true, Ordering::Relaxed);
            self.0.gates().iter().for_each(|g| g.abandon());
        }
    }
}

/// Run all phases. Every bot thread passes every gate, also after a failure; a thread that
/// panics abandons the gates, and every wait is bounded, so none hangs.
pub fn run(multi: &MultiPlan, cfg: &Config) -> Result<Outcome, String> {
    if cfg.names.len() != multi.bots {
        return Err(format!("{} bot names for {} bots", cfg.names.len(), multi.bots));
    }
    let n = multi.bots;
    let shared = Shared {
        multi,
        cfg,
        stop: Arc::new(AtomicBool::new(false)),
        joined: Gate::new(n),
        offset_known: Gate::new(n),
        looked: Gate::new(n),
        judged: Gate::new(n),
        phase_end: Gate::new(n),
        area: Mutex::new(None),
        found: Mutex::new(Survey::default()),
        keep: Mutex::new(HashSet::new()),
        offset: Mutex::new(None),
        out: Mutex::new(Outcome::default()),
        progress: Mutex::new(Instant::now()),
        stopping: Mutex::new(None),
    };
    std::fs::create_dir_all(&cfg.state_dir).map_err(|e| format!("{}: {e}", cfg.state_dir.display()))?;
    let started = Instant::now();
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..n)
            .map(|bot| {
                let shared = &shared;
                scope.spawn(move || {
                    let _alarm = PanicAlarm(shared);
                    runner_bot::bot_main(shared, bot)
                })
            })
            .collect();
        for (bot, thread) in threads.into_iter().enumerate() {
            if thread.join().is_err() {
                shared.fail(bot, "the bot's thread crashed".into());
            }
        }
    });
    let mut out = shared.out.into_inner().unwrap_or_else(|e| e.into_inner());
    out.elapsed = started.elapsed();
    out.reports.sort_by_key(|r| (r.0, r.1));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_end_after_a_stop_or_a_stall() {
        let (s, stall) = (Duration::from_secs, STALL_LIMIT);
        assert_eq!(overdue(None, s(60), stall), None);
        assert!(overdue(None, stall + s(1), stall).is_some());
        assert_eq!(overdue(Some(s(60)), stall + s(1), stall), None);
        assert!(overdue(Some(STOP_PATIENCE + s(1)), s(0), stall).is_some());
    }
}
