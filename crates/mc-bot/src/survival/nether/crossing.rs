//! Going through a portal, one client tick at a time. The server needs the player inside the
//! portal for 80 ticks (survival, default game rule), re-arms a 10 tick cooldown for as long
//! as a player who just arrived stays inside, and only counts ticks that brought a movement
//! packet (docs/RE/nether.md).

use super::dimension::Dim;

/// Ticks to stay outside before entering, so no cooldown is left (the server's is 10).
const CLEAR_TICKS: u32 = 20;
const WALK_LIMIT: u32 = 100;
/// Twice the default delay and some slack for a lagging server.
const HOLD_LIMIT: u32 = 400;
const MAX_REENTRIES: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Be outside the portal (walk out if inside) and wait.
    StayOut,
    /// Walk into the portal.
    WalkIn,
    /// Stand still in the portal and send the position this tick.
    Hold,
    Arrived(Dim),
    Fail(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Clearing,
    Entering,
    Holding,
}

#[derive(Debug)]
pub struct Crossing {
    from: Dim,
    phase: Phase,
    ticks: u32,
    reentries: u32,
    stuck: u32,
}

impl Crossing {
    pub fn new(from: Dim) -> Self {
        Crossing { from, phase: Phase::Clearing, ticks: 0, reentries: 0, stuck: 0 }
    }

    fn to(&mut self, phase: Phase) {
        self.phase = phase;
        self.ticks = 0;
    }

    /// The next thing to do, given where the bot is now.
    pub fn tick(&mut self, now: Dim, inside: bool) -> Act {
        if now != self.from {
            return Act::Arrived(now);
        }
        self.ticks += 1;
        match self.phase {
            Phase::Clearing => {
                if inside {
                    // leaving takes time; the clear count starts once outside
                    self.stuck += 1;
                    self.ticks = 0;
                    if self.stuck > WALK_LIMIT {
                        return Act::Fail("cannot get out of the portal to reset its cooldown");
                    }
                    return Act::StayOut;
                }
                if self.ticks >= CLEAR_TICKS {
                    self.to(Phase::Entering);
                }
                Act::StayOut
            }
            Phase::Entering if inside => {
                self.to(Phase::Holding);
                Act::Hold
            }
            Phase::Entering if self.ticks > WALK_LIMIT => Act::Fail("cannot walk into the portal"),
            Phase::Entering => Act::WalkIn,
            Phase::Holding if !inside => {
                self.reentries += 1;
                if self.reentries > MAX_REENTRIES {
                    return Act::Fail("keeps getting pushed out of the portal");
                }
                self.to(Phase::Entering);
                Act::WalkIn
            }
            Phase::Holding if self.ticks > HOLD_LIMIT => Act::Fail("the server never changed the dimension"),
            Phase::Holding => Act::Hold,
        }
    }
}
