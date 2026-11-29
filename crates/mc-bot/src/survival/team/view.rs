//! What the combat layer sees of the team. Combat code takes a `&mut dyn TeamView` (or the
//! `NoTeam` stand-in when the bot plays alone) and never touches the coordinator itself.

use super::coord::Coordinator;
use super::coop::GuardOrder;
use super::danger::Sighting;
use super::{BotId, Pos, Role, Tick};

#[derive(Debug, Clone, PartialEq)]
pub struct Threat {
    pub kind: String,
    pub pos: Pos,
    pub threat: u8,
}

pub trait TeamView {
    /// Known threats within `r` blocks of `from`, nearest first, at most `max`.
    fn nearest_threats(&self, from: Pos, r: i32, max: usize) -> Vec<Threat>;
    /// Report a mob this bot saw (so the guards know).
    fn report_threat(&mut self, kind: &str, pos: Pos, threat: u8);
    /// Ask for help; true when the team took the request.
    fn call_for_help(&mut self, pos: Pos, severity: u8) -> bool;
    /// The danger has passed.
    fn help_over(&mut self);
    fn my_role(&self) -> Option<Role>;
    fn my_order(&self) -> Option<GuardOrder>;
}

/// A bot with no team: nothing is known, nobody answers.
pub struct NoTeam;

impl TeamView for NoTeam {
    fn nearest_threats(&self, _: Pos, _: i32, _: usize) -> Vec<Threat> {
        Vec::new()
    }
    fn report_threat(&mut self, _: &str, _: Pos, _: u8) {}
    fn call_for_help(&mut self, _: Pos, _: u8) -> bool {
        false
    }
    fn help_over(&mut self) {}
    fn my_role(&self) -> Option<Role> {
        None
    }
    fn my_order(&self) -> Option<GuardOrder> {
        None
    }
}

/// One bot's view of an in-process coordinator.
pub struct CoordView<'a> {
    pub coord: &'a mut Coordinator,
    pub me: BotId,
    pub now: Tick,
}

fn threat_of(s: &Sighting) -> Threat {
    Threat { kind: s.kind.clone(), pos: s.pos, threat: s.threat }
}

impl TeamView for CoordView<'_> {
    fn nearest_threats(&self, from: Pos, r: i32, max: usize) -> Vec<Threat> {
        self.coord.danger.near(from, r).into_iter().take(max).map(threat_of).collect()
    }

    fn report_threat(&mut self, kind: &str, pos: Pos, threat: u8) {
        let s = Sighting { kind: kind.to_string(), pos, tick: self.now, by: self.me, threat };
        self.coord.danger.report(s);
    }

    fn call_for_help(&mut self, pos: Pos, severity: u8) -> bool {
        if !self.coord.bots().contains_key(&self.me) {
            return false;
        }
        self.coord.help.request(self.me, pos, severity, self.now);
        true
    }

    fn help_over(&mut self) {
        self.coord.help.resolve(self.me);
    }

    fn my_role(&self) -> Option<Role> {
        self.coord.role(self.me)
    }

    fn my_order(&self) -> Option<GuardOrder> {
        self.coord.order(self.me)
    }
}
