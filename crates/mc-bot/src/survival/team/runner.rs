//! One bot's team loop: heartbeat, then do what the coordinator says (a task by role, an order,
//! a call for help, shelter). The world side sits behind [`Duties`] and the coordinator side
//! behind [`Link`], so the loop is tested with fakes; `examples/team_bot.rs` plugs in the real
//! survival modules.

use super::coop::GuardOrder;
use super::remote::RemoteView;
use super::transport::Transport;
use super::view::TeamView;
use super::{Caps, Pos, Role, TaskId};
use std::collections::BTreeMap;

/// The coordinator as one bot sees it.
pub trait Link: TeamView {
    fn beat(&mut self, caps: Caps);
    fn claim(&mut self) -> Option<(TaskId, Pos)>;
    fn finish(&mut self, task: TaskId, ok: bool);
    fn gain(&mut self, item: &str, n: i64);
    /// A call for help this bot was sent to answer.
    fn respond(&self) -> Option<(u32, Pos)>;
    fn shelter(&self) -> bool;
}

impl<T: Transport> Link for RemoteView<T> {
    fn beat(&mut self, caps: Caps) {
        RemoteView::beat(self, caps);
    }
    fn claim(&mut self) -> Option<(TaskId, Pos)> {
        RemoteView::claim(self)
    }
    fn finish(&mut self, task: TaskId, ok: bool) {
        RemoteView::finish(self, task, ok);
    }
    fn gain(&mut self, item: &str, n: i64) {
        RemoteView::gain(self, item, n);
    }
    fn respond(&self) -> Option<(u32, Pos)> {
        self.respond
    }
    fn shelter(&self) -> bool {
        self.shelter
    }
}

/// What a bot can do in the world. Each call is one bounded slice of work (seconds to a few
/// minutes), so the loop keeps beating; `Err` means the slice failed.
pub trait Duties {
    fn caps(&mut self) -> Caps;
    fn carried(&mut self) -> BTreeMap<String, i64>;
    fn gather(&mut self, at: Pos) -> Result<(), String>;
    fn build(&mut self, at: Pos) -> Result<(), String>;
    /// Escort, intercept or hold; combat's `Fighter` takes over by itself when a mob is near.
    fn guard(&mut self, order: Option<GuardOrder>) -> Result<(), String>;
    fn respond(&mut self, at: Pos) -> Result<(), String>;
    fn shelter(&mut self) -> Result<(), String>;
    fn idle(&mut self);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Responded,
    Sheltered,
    Guarded,
    Worked { task: TaskId, ok: bool },
    Idle,
}

pub struct Runner<L: Link, D: Duties> {
    pub link: L,
    pub duties: D,
    seen: BTreeMap<String, i64>,
}

impl<L: Link, D: Duties> Runner<L, D> {
    pub fn new(link: L, duties: D) -> Self {
        Runner { link, duties, seen: BTreeMap::new() }
    }

    /// Report what was picked up since the last look (only gains; spending is not reported).
    fn report_gains(&mut self) {
        let now = self.duties.carried();
        for (item, n) in &now {
            let gained = n - self.seen.get(item).copied().unwrap_or(0);
            if gained > 0 {
                self.link.gain(item, gained);
            }
        }
        self.seen = now;
    }

    pub fn step(&mut self) -> Step {
        let caps = self.duties.caps();
        self.link.beat(caps);
        if let Some((_, at)) = self.link.respond() {
            let _ = self.duties.respond(at);
            return Step::Responded;
        }
        if self.link.shelter() {
            let _ = self.duties.shelter();
            return Step::Sheltered;
        }
        match self.link.my_role() {
            Some(Role::Guard) => {
                let order = self.link.my_order();
                let _ = self.duties.guard(order);
                Step::Guarded
            }
            Some(role @ (Role::Builder | Role::Gatherer | Role::Miner)) => {
                let Some((task, at)) = self.link.claim() else {
                    self.duties.idle();
                    return Step::Idle;
                };
                let done = if role == Role::Builder { self.duties.build(at) } else { self.duties.gather(at) };
                self.report_gains();
                self.link.finish(task, done.is_ok());
                Step::Worked { task, ok: done.is_ok() }
            }
            _ => {
                self.duties.idle();
                Step::Idle
            }
        }
    }

    /// Join, then step until `stop` says so.
    pub fn run(&mut self, mut stop: impl FnMut() -> bool) {
        self.seen = self.duties.carried();
        while !stop() {
            self.step();
        }
    }
}
