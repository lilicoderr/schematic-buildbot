//! The danger board: mob sightings reported by guards (and anyone else) with a time to live.

use super::{dist2, BotId, Pos, Tick};

#[derive(Debug, Clone, PartialEq)]
pub struct Sighting {
    pub kind: String,
    pub pos: Pos,
    pub tick: Tick,
    pub by: BotId,
    /// 1 (a spider by day) to 10 (a creeper next to the builders).
    pub threat: u8,
}

#[derive(Debug, Default)]
pub struct DangerBoard {
    list: Vec<Sighting>,
    ttl: Tick,
}

/// Sightings of the same kind closer than this are one mob that moved.
const MERGE_R2: i64 = 4 * 4;

impl DangerBoard {
    pub fn new(ttl: Tick) -> Self {
        DangerBoard { list: Vec::new(), ttl }
    }

    pub fn report(&mut self, s: Sighting) {
        let same = self.list.iter_mut().find(|o| o.kind == s.kind && dist2(o.pos, s.pos) <= MERGE_R2);
        match same {
            Some(o) => *o = s,
            None => self.list.push(s),
        }
    }

    pub fn prune(&mut self, now: Tick) {
        let ttl = self.ttl;
        self.list.retain(|s| s.tick + ttl > now);
    }

    pub fn all(&self) -> &[Sighting] {
        &self.list
    }

    /// Sightings within `r` blocks of `p`, nearest first.
    pub fn near(&self, p: Pos, r: i32) -> Vec<&Sighting> {
        let r2 = i64::from(r) * i64::from(r);
        let mut v: Vec<&Sighting> = self.list.iter().filter(|s| dist2(s.pos, p) <= r2).collect();
        v.sort_by_key(|s| (dist2(s.pos, p), s.tick));
        v
    }

    /// Total threat of everything on the board.
    pub fn level(&self) -> u32 {
        self.list.iter().map(|s| u32::from(s.threat)).sum()
    }

    pub fn clear_near(&mut self, p: Pos, r: i32) {
        let r2 = i64::from(r) * i64::from(r);
        self.list.retain(|s| dist2(s.pos, p) > r2);
    }
}
