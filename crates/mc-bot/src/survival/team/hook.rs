//! Combat's one link to the team: while a fight runs, the mobs the fighter sees go to the
//! danger board (`report_threat`), and a bot in trouble calls for help. The fight loop only
//! calls [`Fighter::tell_team`]; with no team attached that does nothing.

use super::view::TeamView;
use super::{Pos, Tick};
use crate::survival::combat::fighter::Fighter;
use crate::survival::combat::mobs::MobKind;
use std::collections::BTreeMap;

/// A mob as the team hears of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub kind: String,
    pub pos: Pos,
    pub threat: u8,
}

pub fn kind_name(k: MobKind) -> (String, u8) {
    match k {
        MobKind::Creeper => ("creeper".into(), 8),
        MobKind::Skeleton => ("skeleton".into(), 5),
        MobKind::Spider => ("spider".into(), 4),
        MobKind::Zombie => ("zombie".into(), 3),
        MobKind::Other(id) => (format!("mob{id}"), 4),
    }
}

/// Below this health a fight is worth a call for help.
const HURT: f32 = 8.0;
/// This many mobs at once are worth a call for help.
const CROWD: usize = 3;

pub struct Reporter {
    /// Ticks between two reports of the same kind (and between help retries).
    pub every: Tick,
    last: BTreeMap<String, Tick>,
    helping: bool,
    last_call: Option<Tick>,
}

impl Reporter {
    pub fn new(every: Tick) -> Self {
        Reporter { every, last: BTreeMap::new(), helping: false, last_call: None }
    }

    pub fn update(&mut self, view: &mut dyn TeamView, tick: Tick, me: Pos, health: f32, mobs: &[Seen]) {
        for m in mobs {
            if self.last.get(&m.kind).is_none_or(|t| tick >= t + self.every) {
                self.last.insert(m.kind.clone(), tick);
                view.report_threat(&m.kind, m.pos, m.threat);
            }
        }
        let trouble = !mobs.is_empty() && (health <= HURT || mobs.len() >= CROWD);
        if trouble && !self.helping && self.last_call.is_none_or(|t| tick >= t + self.every) {
            self.last_call = Some(tick);
            let severity = (mobs.iter().map(|m| m.threat).max().unwrap_or(1)).min(9);
            self.helping = view.call_for_help(me, severity);
        } else if mobs.is_empty() && self.helping {
            view.help_over();
            self.helping = false;
        }
    }
}

impl Fighter {
    /// Called once per fight tick.
    pub fn tell_team(&mut self) {
        if self.team.is_none() {
            return;
        }
        let f = self.hands.client.feet;
        let mobs: Vec<Seen> = self
            .tracker
            .mobs()
            .iter()
            .map(|m| {
                let (kind, threat) = kind_name(m.kind());
                Seen { kind, pos: (m.pos.x.floor() as i32, m.pos.y.floor() as i32, m.pos.z.floor() as i32), threat }
            })
            .collect();
        let (me, health, tick) = ((f.x.floor() as i32, f.y.floor() as i32, f.z.floor() as i32), self.hands.vitals.health, u64::from(self.stats.ticks));
        if let Some((view, rep)) = self.team.as_mut() {
            rep.update(view.as_mut(), tick, me, health, &mobs);
        }
    }
}
