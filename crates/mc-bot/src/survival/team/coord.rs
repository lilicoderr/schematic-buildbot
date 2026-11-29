//! The coordinator: owns the shared state and answers the bots' messages. It runs in one
//! process (a thread, or a small server); bots reach it through a `transport`.

use super::alloc::{activity, Allocator, Demand};
use super::board::{TaskBoard, TaskKind, TaskState};
use super::coop::{assign_guards, GuardOrder, HelpDesk};
use super::danger::{DangerBoard, Sighting};
use super::ledger::Ledger;
use super::msg::{Msg, Reply};
use super::view::Threat;
use super::{Activity, BotId, Caps, Pos, Role, Tick};
use std::collections::BTreeMap;

pub struct Coordinator {
    pub board: TaskBoard,
    pub ledger: Ledger,
    pub danger: DangerBoard,
    pub alloc: Allocator,
    pub help: HelpDesk,
    pub night: bool,
    pub farm_work: bool,
    /// Task lease length in ticks.
    pub lease: Tick,
    /// A bot that sent nothing for this long has left the team.
    pub silent_after: Tick,
    bots: BTreeMap<BotId, Caps>,
    last_seen: BTreeMap<BotId, Tick>,
    orders: BTreeMap<BotId, GuardOrder>,
    answers: BTreeMap<BotId, (u32, Pos)>,
    demand: Demand,
}

impl Coordinator {
    pub fn new(depot: Option<Pos>) -> Self {
        Coordinator {
            board: TaskBoard::new(),
            ledger: Ledger::new(depot),
            danger: DangerBoard::new(600),
            alloc: Allocator::new(400, 1),
            help: HelpDesk::new(200),
            night: false,
            farm_work: false,
            lease: 200,
            silent_after: 300,
            bots: BTreeMap::new(),
            last_seen: BTreeMap::new(),
            orders: BTreeMap::new(),
            answers: BTreeMap::new(),
            demand: Demand::default(),
        }
    }

    pub fn bots(&self) -> &BTreeMap<BotId, Caps> {
        &self.bots
    }

    pub fn demand(&self) -> &Demand {
        &self.demand
    }

    pub fn role(&self, bot: BotId) -> Option<Role> {
        self.alloc.role(bot)
    }

    pub fn order(&self, bot: BotId) -> Option<GuardOrder> {
        self.orders.get(&bot).copied()
    }

    fn compute_demand(&mut self) {
        let unfinished = |k: TaskKind, b: &TaskBoard| b.tasks().filter(|t| t.kind == k && !matches!(t.state, TaskState::Done | TaskState::Failed)).count();
        self.demand = Demand {
            build_work: unfinished(TaskKind::Build, &self.board) as u32,
            deficit: self.ledger.total_deficit() - self.ledger.mining_deficit(),
            mine_deficit: self.ledger.mining_deficit(),
            haulable: self.ledger.ready_to_haul(),
            danger: self.danger.level(),
            night: self.night,
            farm_work: self.farm_work || unfinished(TaskKind::Farm, &self.board) > 0,
        };
    }

    /// The periodic work: forget old things, rebalance roles, hand out guard orders and help.
    pub fn tick(&mut self, now: Tick) {
        let gone: Vec<BotId> = self.last_seen.iter().filter(|(_, t)| **t + self.silent_after <= now).map(|(b, _)| *b).collect();
        for b in gone {
            self.remove(b);
        }
        self.danger.prune(now);
        self.board.expire(now);
        self.help.expire(now);
        self.compute_demand();
        self.alloc.rebalance(now, &self.bots, &self.demand);
        let at = |role: Role| -> Vec<(BotId, Pos)> { self.alloc.members(role).into_iter().filter_map(|b| self.bots.get(&b).map(|c| (b, c.pos))).collect() };
        self.orders = assign_guards(&at(Role::Guard), &at(Role::Builder), &self.danger);
        let live: Vec<u32> = self.help.requests().iter().map(|r| r.id).collect();
        self.answers.retain(|_, (req, _)| live.contains(req));
        let able: Vec<(BotId, Pos)> = self.alloc.members(Role::Guard).into_iter().filter_map(|b| self.bots.get(&b).filter(|c| c.score(Role::Guard) > 0).map(|c| (b, c.pos))).collect();
        for (g, req, pos) in self.help.dispatch(&able) {
            self.answers.insert(g, (req, pos));
        }
    }

    fn remove(&mut self, bot: BotId) {
        self.bots.remove(&bot);
        self.last_seen.remove(&bot);
        self.orders.remove(&bot);
        self.answers.remove(&bot);
        self.board.release_all(bot);
        self.help.resolve(bot);
    }

    fn role_reply(&self, bot: BotId) -> Reply {
        match self.alloc.role(bot) {
            Some(role) => Reply::Role { role, shelter: activity(role, &self.demand) == Activity::Shelter },
            None => Reply::Denied("no role yet".to_string()),
        }
    }

    pub fn handle(&mut self, m: Msg, now: Tick) -> Reply {
        let bot = m.bot();
        if let Msg::Hello { caps, .. } = &m {
            self.bots.insert(bot, *caps);
            self.last_seen.insert(bot, now);
            self.compute_demand();
            self.alloc.rebalance(now, &self.bots, &self.demand);
            return self.role_reply(bot);
        }
        if !self.bots.contains_key(&bot) {
            return Reply::Denied("unknown bot".to_string());
        }
        self.last_seen.insert(bot, now);
        let held = |ok: bool| if ok { Reply::Ok } else { Reply::Denied("not the holder".to_string()) };
        match m {
            Msg::Hello { .. } => Reply::Ok,
            Msg::Beat { caps, .. } => {
                self.bots.insert(bot, caps);
                if let Some((req, pos)) = self.answers.get(&bot) {
                    return Reply::Respond { req: *req, pos: *pos };
                }
                match (self.alloc.role(bot), self.orders.get(&bot)) {
                    (Some(Role::Guard), Some(o)) => Reply::Order(*o),
                    _ => self.role_reply(bot),
                }
            }
            Msg::Claim { .. } => {
                let (Some(role), Some(caps)) = (self.alloc.role(bot), self.bots.get(&bot).copied()) else { return Reply::NoTask };
                if activity(role, &self.demand) == Activity::Shelter {
                    return Reply::NoTask;
                }
                match self.board.claim(bot, role, &caps, now, self.lease).and_then(|id| self.board.get(id)) {
                    Some(t) => Reply::Task { id: t.id, pos: t.pos },
                    None => Reply::NoTask,
                }
            }
            Msg::Renew { task, .. } => held(self.board.renew(bot, task, now, self.lease)),
            Msg::Done { task, .. } => held(self.board.complete(bot, task)),
            Msg::Fail { task, .. } => held(self.board.fail(bot, task)),
            Msg::Seen { kind, pos, threat, .. } => {
                self.danger.report(Sighting { kind, pos, tick: now, by: bot, threat });
                Reply::Ok
            }
            Msg::Help { pos, severity, .. } => {
                self.help.request(bot, pos, severity, now);
                Reply::Ok
            }
            Msg::HelpOver { .. } => {
                self.help.resolve(bot);
                Reply::Ok
            }
            Msg::Gain { item, n, .. } => {
                self.ledger.gain(bot, &item, n);
                Reply::Ok
            }
            Msg::Drop { item, n, .. } => self.ledger.deposit(bot, &item, n).map_or_else(Reply::Denied, |_| Reply::Ok),
            Msg::Take { item, n, .. } => self.ledger.withdraw(bot, &item, n).map_or_else(Reply::Denied, |_| Reply::Ok),
            Msg::Query { pos, r, .. } => {
                let near = self.danger.near(pos, r.clamp(0, 128));
                Reply::Threats(near.into_iter().take(8).map(|s| Threat { kind: s.kind.clone(), pos: s.pos, threat: s.threat }).collect())
            }
            Msg::Bye { .. } => {
                self.remove(bot);
                Reply::Ok
            }
        }
    }
}
