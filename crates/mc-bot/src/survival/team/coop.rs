//! Cooperation: guards escort builders and intercept threats, and a bot in trouble calls for
//! help; the nearest free guard answers.

use super::danger::DangerBoard;
use super::{dist2, BotId, Pos, Tick};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardOrder {
    Escort(BotId),
    Intercept(Pos),
    Patrol,
}

/// A threat this close to a builder is worth an interception.
const COVER_R: i32 = 24;
/// From this threat on, two guards go.
const HEAVY: u8 = 7;

/// Orders for every guard: intercept sightings near builders (worst first, nearest free guard),
/// the rest cover the builder with the fewest guards. Deterministic.
pub fn assign_guards(guards: &[(BotId, Pos)], builders: &[(BotId, Pos)], danger: &DangerBoard) -> BTreeMap<BotId, GuardOrder> {
    let mut free: Vec<(BotId, Pos)> = guards.to_vec();
    free.sort_by_key(|g| g.0);
    let mut out = BTreeMap::new();
    let mut sights: Vec<_> = danger
        .all()
        .iter()
        .filter(|s| builders.iter().any(|b| dist2(b.1, s.pos) <= i64::from(COVER_R).pow(2)))
        .collect();
    sights.sort_by_key(|s| (std::cmp::Reverse(s.threat), s.tick, s.pos));
    for s in sights {
        for _ in 0..if s.threat >= HEAVY { 2 } else { 1 } {
            let Some(i) = (0..free.len()).min_by_key(|i| (dist2(free[*i].1, s.pos), free[*i].0)) else { break };
            let (id, _) = free.remove(i);
            out.insert(id, GuardOrder::Intercept(s.pos));
        }
    }
    let mut cover: BTreeMap<BotId, usize> = builders.iter().map(|b| (b.0, 0)).collect();
    for (id, pos) in free {
        let pick = builders.iter().min_by_key(|b| (cover[&b.0], dist2(b.1, pos), b.0));
        match pick {
            Some(b) => {
                *cover.entry(b.0).or_default() += 1;
                out.insert(id, GuardOrder::Escort(b.0));
            }
            None => {
                out.insert(id, GuardOrder::Patrol);
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct HelpRequest {
    pub id: u32,
    pub from: BotId,
    pub pos: Pos,
    pub severity: u8,
    pub tick: Tick,
    pub responders: Vec<BotId>,
}

#[derive(Debug)]
pub struct HelpDesk {
    reqs: Vec<HelpRequest>,
    next: u32,
    /// A request nobody resolved is dropped after this long.
    pub timeout: Tick,
}

impl HelpDesk {
    pub fn new(timeout: Tick) -> Self {
        HelpDesk { reqs: Vec::new(), next: 0, timeout }
    }

    pub fn requests(&self) -> &[HelpRequest] {
        &self.reqs
    }

    /// A bot's open request is updated (position, severity), never duplicated.
    pub fn request(&mut self, from: BotId, pos: Pos, severity: u8, now: Tick) -> u32 {
        if let Some(r) = self.reqs.iter_mut().find(|r| r.from == from) {
            r.pos = pos;
            r.severity = severity.max(r.severity);
            r.tick = now;
            return r.id;
        }
        self.next += 1;
        self.reqs.push(HelpRequest { id: self.next, from, pos, severity, tick: now, responders: Vec::new() });
        self.next
    }

    pub fn resolve(&mut self, from: BotId) -> bool {
        let n = self.reqs.len();
        self.reqs.retain(|r| r.from != from);
        n != self.reqs.len()
    }

    pub fn expire(&mut self, now: Tick) {
        let t = self.timeout;
        self.reqs.retain(|r| r.tick + t > now);
    }

    /// Send the nearest guard that is not busy to every request that lacks responders (worst
    /// and oldest first). `guards` are the guards that may answer (healthy enough, on duty).
    /// Returns the new (guard, request id, position) answers.
    pub fn dispatch(&mut self, guards: &[(BotId, Pos)]) -> Vec<(BotId, u32, Pos)> {
        let mut order: Vec<usize> = (0..self.reqs.len()).collect();
        order.sort_by_key(|i| (std::cmp::Reverse(self.reqs[*i].severity), self.reqs[*i].tick, self.reqs[*i].id));
        let mut out = Vec::new();
        for i in order {
            let want = if self.reqs[i].severity >= HEAVY { 2 } else { 1 };
            while self.reqs[i].responders.len() < want {
                let busy = |g: BotId| self.reqs.iter().any(|r| r.responders.contains(&g));
                let pos = self.reqs[i].pos;
                let from = self.reqs[i].from;
                let pick = guards.iter().filter(|g| g.0 != from && !busy(g.0)).min_by_key(|g| (dist2(g.1, pos), g.0));
                let Some(g) = pick else { break };
                self.reqs[i].responders.push(g.0);
                out.push((g.0, self.reqs[i].id, pos));
            }
        }
        out
    }
}
