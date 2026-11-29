//! Dynamic role allocation: how many bots each role needs now (from the team's demand), and a
//! rebalance that moves few bots, each only after it has held its role for a while.

use super::{BotId, Caps, Role, Tick, Activity};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct Demand {
    /// Blocks still to place.
    pub build_work: u32,
    /// Items the team still has to gather (sum over items).
    pub deficit: i64,
    /// The part of the gathering that is mining (stone, ores).
    pub mine_deficit: i64,
    /// Items waiting in the depot that builders need.
    pub haulable: i64,
    /// Total threat on the danger board.
    pub danger: u32,
    pub night: bool,
    pub farm_work: bool,
}

impl Demand {
    /// Any work at all (not counting danger and night).
    pub fn working(&self) -> bool {
        self.build_work > 0 || self.deficit > 0 || self.mine_deficit > 0 || self.haulable > 0 || self.farm_work
    }

    /// Nothing to do and nothing to fear: roles stay as they are.
    pub fn idle(&self) -> bool {
        !self.working() && self.danger == 0 && !self.night
    }
}

/// At this danger a guard may be pulled in without waiting for its hold time.
pub const URGENT_DANGER: u32 = 8;

/// How many bots per role. Every role with demand gets at least one bot (in priority order)
/// before any role gets a second; the rest is shared by weight (largest remainder).
pub fn targets(n: usize, d: &Demand) -> BTreeMap<Role, usize> {
    let grow = |x: i64| 1.0 + (x as f64 / 100.0).min(3.0);
    let mut w: Vec<(Role, f64)> = vec![
        (Role::Builder, if d.build_work > 0 { 4.0 } else { 0.0 }),
        (Role::Guard, guard_weight(n, d)),
        (Role::Gatherer, if d.deficit > 0 { grow(d.deficit) } else { 0.0 }),
        (Role::Miner, if d.mine_deficit > 0 { grow(d.mine_deficit) } else { 0.0 }),
        (Role::Hauler, if d.haulable > 0 && n >= 4 { 1.0 } else { 0.0 }),
        (Role::Farmer, if !d.farm_work { 0.0 } else if d.night { 0.5 } else { 1.0 }),
    ];
    if w.iter().all(|(_, x)| *x <= 0.0) {
        w[2].1 = 1.0;
    }
    let mut out: BTreeMap<Role, usize> = Role::ALL.iter().map(|r| (*r, 0)).collect();
    let mut left = n;
    for (r, x) in &w {
        if *x > 0.0 && left > 0 {
            *out.entry(*r).or_default() += 1;
            left -= 1;
        }
    }
    let total: f64 = w.iter().map(|(_, x)| x).sum();
    let ideal: Vec<f64> = w.iter().map(|(_, x)| x / total * left as f64).collect();
    let mut rem: Vec<(usize, f64)> = Vec::new();
    for (i, (r, _)) in w.iter().enumerate() {
        let f = ideal[i].floor();
        *out.entry(*r).or_default() += f as usize;
        left -= f as usize;
        rem.push((i, ideal[i] - f));
    }
    rem.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));
    for (i, _) in rem.into_iter().take(left) {
        *out.entry(w[i].0).or_default() += 1;
    }
    out
}

fn guard_weight(n: usize, d: &Demand) -> f64 {
    if d.danger > 0 || d.night {
        return 1.0 + (f64::from(d.danger) / 5.0).min(3.0) + if d.night { 1.5 } else { 0.0 };
    }
    // a lookout only while there is work to protect; with no demand at all nobody guards
    if n >= 3 && d.working() {
        0.5
    } else {
        0.0
    }
}

/// Night and danger change what a role does, not the role: farmers and gatherers shelter.
pub fn activity(role: Role, d: &Demand) -> Activity {
    let exposed = matches!(role, Role::Farmer | Role::Gatherer | Role::Hauler);
    if exposed && (d.night || d.danger >= URGENT_DANGER) {
        Activity::Shelter
    } else {
        Activity::Work
    }
}

#[derive(Debug)]
pub struct Allocator {
    roles: BTreeMap<BotId, Role>,
    since: BTreeMap<BotId, Tick>,
    /// A bot keeps its role at least this long.
    pub min_hold: Tick,
    /// Role changes per rebalance (new bots do not count).
    pub max_moves: usize,
}

impl Allocator {
    pub fn new(min_hold: Tick, max_moves: usize) -> Self {
        Allocator { roles: BTreeMap::new(), since: BTreeMap::new(), min_hold, max_moves }
    }

    pub fn role(&self, bot: BotId) -> Option<Role> {
        self.roles.get(&bot).copied()
    }

    pub fn count(&self, role: Role) -> usize {
        self.roles.values().filter(|r| **r == role).count()
    }

    pub fn members(&self, role: Role) -> Vec<BotId> {
        self.roles.iter().filter(|(_, r)| **r == role).map(|(b, _)| *b).collect()
    }

    /// Returns every (bot, new role) that changed, new bots included.
    pub fn rebalance(&mut self, now: Tick, bots: &BTreeMap<BotId, Caps>, d: &Demand) -> Vec<(BotId, Role)> {
        self.roles.retain(|b, _| bots.contains_key(b));
        self.since.retain(|b, _| bots.contains_key(b));
        let t = targets(bots.len(), d);
        let mut changes = Vec::new();
        let mut fresh: Vec<BotId> = bots.keys().filter(|b| !self.roles.contains_key(b)).copied().collect();
        while !fresh.is_empty() {
            let role = Self::most_wanted(&t, |r| self.count(r)).unwrap_or(Role::Gatherer);
            let best = fresh.iter().copied().max_by_key(|b| (bots[b].score(role), std::cmp::Reverse(*b)));
            let Some(b) = best else { break };
            fresh.retain(|x| *x != b);
            self.set(b, role, now);
            changes.push((b, role));
        }
        let moves = if d.idle() { 0 } else { self.max_moves };
        for _ in 0..moves {
            let Some(to) = Self::most_wanted(&t, |r| self.count(r)).filter(|r| self.count(*r) < t[r]) else { break };
            let from = Role::ALL.into_iter().filter(|r| self.count(*r) > t[r]).max_by_key(|r| self.count(*r) - t[r]);
            let Some(from) = from else { break };
            let urgent = to == Role::Guard && d.danger >= URGENT_DANGER;
            let pick = self
                .members(from)
                .into_iter()
                .filter(|b| urgent || now >= self.since[b] + self.min_hold)
                .filter(|b| bots[b].score(to) > 0)
                .max_by_key(|b| (bots[b].score(to) - bots[b].score(from), std::cmp::Reverse(*b)));
            let Some(b) = pick else { break };
            self.set(b, to, now);
            changes.push((b, to));
        }
        changes
    }

    fn set(&mut self, b: BotId, r: Role, now: Tick) {
        self.roles.insert(b, r);
        self.since.insert(b, now);
    }

    /// The role furthest below its target (ties: role order); if none is below, the largest target.
    fn most_wanted(t: &BTreeMap<Role, usize>, have: impl Fn(Role) -> usize) -> Option<Role> {
        let gap = |r: Role| t[&r] as i64 - have(r) as i64;
        let below = Role::ALL.into_iter().filter(|r| gap(*r) > 0).max_by_key(|r| (gap(*r), std::cmp::Reverse(*r)));
        below.or_else(|| Role::ALL.into_iter().max_by_key(|r| (t[r], std::cmp::Reverse(*r))))
    }
}
