//! `TeamView` for a bot in its own process: every call goes to the coordinator over a
//! `Transport`. Calls never block for long and never fail the caller: when the coordinator does
//! not answer in time, the bot just plays as if alone (no threats known, no help coming).

use super::coop::GuardOrder;
use super::msg::{Msg, Reply};
use super::tcp::request;
use super::transport::Transport;
use super::view::{TeamView, Threat};
use super::{BotId, Caps, Pos, Role, TaskId};
use std::cell::RefCell;
use std::time::Duration;

pub struct RemoteView<T: Transport> {
    t: RefCell<T>,
    me: BotId,
    wait: Duration,
    role: Option<Role>,
    order: Option<GuardOrder>,
    /// Set by `beat` when the coordinator sent this bot to answer a call for help.
    pub respond: Option<(u32, Pos)>,
    pub shelter: bool,
}

impl<T: Transport> RemoteView<T> {
    pub fn new(t: T, me: BotId, wait: Duration) -> Self {
        RemoteView { t: RefCell::new(t), me, wait, role: None, order: None, respond: None, shelter: false }
    }

    fn ask(&self, m: &Msg) -> Option<Reply> {
        let line = request(&mut *self.t.borrow_mut(), &m.encode(), self.wait).ok()??;
        Reply::decode(&line)
    }

    fn apply(&mut self, r: Option<Reply>) {
        self.respond = None;
        match r {
            Some(Reply::Role { role, shelter }) => {
                self.role = Some(role);
                self.shelter = shelter;
                self.order = None;
            }
            Some(Reply::Order(o)) => self.order = Some(o),
            Some(Reply::Respond { req, pos }) => self.respond = Some((req, pos)),
            _ => {}
        }
    }

    /// Join the team; the reply gives the first role.
    pub fn hello(&mut self, caps: Caps) {
        let r = self.ask(&Msg::Hello { bot: self.me, caps });
        self.apply(r);
    }

    /// The heartbeat: tells the coordinator where this bot is and learns its role, guard order
    /// or help call.
    pub fn beat(&mut self, caps: Caps) {
        let r = self.ask(&Msg::Beat { bot: self.me, caps });
        self.apply(r);
    }

    pub fn me(&self) -> BotId {
        self.me
    }

    /// Ask for a task of this bot's role: `(id, pos)`, or `None` when nothing is open.
    pub fn claim(&self) -> Option<(TaskId, Pos)> {
        match self.ask(&Msg::Claim { bot: self.me }) {
            Some(Reply::Task { id, pos }) => Some((id, pos)),
            _ => None,
        }
    }

    /// Keep a claimed task; false when the lease is lost.
    pub fn renew(&self, task: TaskId) -> bool {
        matches!(self.ask(&Msg::Renew { bot: self.me, task }), Some(Reply::Ok))
    }

    pub fn finish(&self, task: TaskId, ok: bool) {
        let bot = self.me;
        self.ask(&if ok { Msg::Done { bot, task } } else { Msg::Fail { bot, task } });
    }

    /// Tell the ledger what this bot picked up.
    pub fn gain(&self, item: &str, n: i64) {
        self.ask(&Msg::Gain { bot: self.me, item: item.to_string(), n });
    }
}

impl<T: Transport> TeamView for RemoteView<T> {
    fn nearest_threats(&self, from: Pos, r: i32, max: usize) -> Vec<Threat> {
        match self.ask(&Msg::Query { bot: self.me, pos: from, r }) {
            Some(Reply::Threats(v)) => v.into_iter().take(max).collect(),
            _ => Vec::new(),
        }
    }

    fn report_threat(&mut self, kind: &str, pos: Pos, threat: u8) {
        let kind = kind.replace([' ', ':'], "_");
        self.ask(&Msg::Seen { bot: self.me, kind, pos, threat });
    }

    fn call_for_help(&mut self, pos: Pos, severity: u8) -> bool {
        matches!(self.ask(&Msg::Help { bot: self.me, pos, severity }), Some(Reply::Ok))
    }

    fn help_over(&mut self) {
        self.ask(&Msg::HelpOver { bot: self.me });
    }

    fn my_role(&self) -> Option<Role> {
        self.role
    }

    fn my_order(&self) -> Option<GuardOrder> {
        self.order
    }
}
