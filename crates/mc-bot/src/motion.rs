//! Level walking along several cells without stopping at each one.

use crate::world::Vec3;

/// Ground distance per 20 Hz tick when walking (4.2 blocks/s; vanilla walks 4.317).
pub const WALK_STEP: f64 = 0.21;
/// Ground distance per tick when sprinting (5.6 blocks/s; vanilla sprints 5.612). Far below the
/// server's 10 blocks per tick limit (docs/RE/movement.md).
pub const SPRINT_STEP: f64 = 0.28;

/// One tick of movement along the polyline `from -> path[*next..]`: moves exactly `step` blocks
/// (or to the end), carrying the remainder across corners. The height never changes.
pub fn advance(from: Vec3, path: &[Vec3], next: &mut usize, step: f64) -> Vec3 {
    let mut at = from;
    let mut left = step;
    while *next < path.len() {
        let t = path[*next];
        let d = (t.x - at.x).hypot(t.z - at.z);
        if d <= left + 1e-9 {
            at = Vec3::new(t.x, at.y, t.z);
            left -= d;
            *next += 1;
        } else {
            return Vec3::new(
                at.x + (t.x - at.x) / d * left,
                at.y,
                at.z + (t.z - at.z) / d * left,
            );
        }
    }
    at
}

/// Feet height above the take-off surface on ticks 1..=3 of a vanilla jump (0.42 initial velocity).
pub const JUMP_ARC: [f64; 3] = [0.42, 0.7532, 1.0013];
/// How far the player can drift from a cell centre before its 0.6 wide box enters the next cell.
const EDGE_ROOM: f64 = 0.2;

/// The airborne positions, one per tick, of a jump from the cell centre `from` up one block onto
/// the neighbouring cell centre `to`. Like a vanilla jump it drifts while rising, but never into
/// the target column before the feet are above its block; at the top it moves on at `stride`.
pub fn jump_ticks(from: Vec3, to: Vec3, stride: f64) -> Vec<Vec3> {
    let (dx, dz) = (to.x - from.x, to.z - from.z);
    let dist = dx.hypot(dz).max(1e-9);
    let at = |gone: f64, y: f64| Vec3::new(from.x + dx / dist * gone, y, from.z + dz / dist * gone);
    let mut out = Vec::new();
    let mut gone = 0.0;
    for (k, rise) in JUMP_ARC.into_iter().enumerate() {
        let limit = if k + 1 < JUMP_ARC.len() {
            EDGE_ROOM.min(dist)
        } else {
            dist
        };
        let share = if k + 1 < JUMP_ARC.len() {
            EDGE_ROOM / (JUMP_ARC.len() - 1) as f64
        } else {
            stride
        };
        gone = (gone + share).min(limit);
        out.push(at(gone, from.y + rise));
    }
    while dist - gone > 1e-9 {
        gone = (gone + stride).min(dist);
        out.push(at(gone, from.y + JUMP_ARC[JUMP_ARC.len() - 1]));
    }
    out
}

/// At most one move packet goes out per client tick (`crate::tick::tick_ms`).
/// What the guard decided about one move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Admit {
    /// Send this position now.
    Send(Vec3),
    /// A move went out less than a tick ago: wait this many ms, then ask again.
    Wait(u64),
    /// The bot is dead (or waiting for the respawn position): send nothing.
    Dead,
}

/// Debug counters of the guard.
#[derive(Debug, Default, Clone, Copy)]
pub struct MoveStats {
    pub sent: u64,
    /// Moves delayed to keep to one per tick.
    pub deferred: u64,
    /// Moves not sent because the bot was dead. The server measures a move from where the dead
    /// player lies, so anything sent after a respawn from a stale spot is a huge jump.
    pub while_dead: u64,
}

/// The single choke point for position packets: one per tick, none while dead.
#[derive(Debug, Default)]
pub struct MoveGuard {
    last_ms: Option<u64>,
    dead: bool,
    /// Deaths seen: one per alive-to-dead change, however many health-0 packets arrive.
    pub deaths: u32,
    pub stats: MoveStats,
}

impl MoveGuard {
    /// The bot died: no move goes out until the server has placed it again ([`Self::teleported`]).
    pub fn died(&mut self) {
        self.dead = true;
    }

    pub fn is_dead(&self) -> bool {
        self.dead
    }

    /// A health update from the server; `true` when it is a new death. Further zero-health
    /// updates while already dead (the death screen repeats them) are not one.
    pub fn on_health(&mut self, health: f32) -> bool {
        if health > 0.0 || self.dead {
            return false;
        }
        self.dead = true;
        self.deaths += 1;
        true
    }

    /// The server set our position and we confirmed it at `now_ms`: alive again. The server judges
    /// a move against its own position at the start of its tick, and a teleport it has just
    /// accepted is not that position until the next tick starts. A move sent at once is measured
    /// from the old spot ("moved too quickly", corrected back). So the first move waits two client
    /// ticks after the confirm.
    pub fn teleported(&mut self, now_ms: u64) {
        self.dead = false;
        self.last_ms = Some(now_ms + crate::tick::tick_ms());
    }

    pub fn admit(&mut self, to: Vec3, now_ms: u64) -> Admit {
        if self.dead {
            self.stats.while_dead += 1;
            return Admit::Dead;
        }
        if let Some(at) = self.last_ms {
            let age = now_ms.saturating_sub(at);
            if age < crate::tick::tick_ms() {
                self.stats.deferred += 1;
                return Admit::Wait(crate::tick::tick_ms() - age);
            }
        }
        self.last_ms = Some(now_ms);
        self.stats.sent += 1;
        Admit::Send(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, z: f64) -> Vec3 {
        Vec3::new(x, 65.0, z)
    }

    #[test]
    fn death_respawn_teleport_health_is_one_death_and_no_move_before_the_confirm() {
        let mut g = MoveGuard::default();
        assert!(matches!(g.admit(p(1.0, 1.0), 0), Admit::Send(_)));
        assert!(g.on_health(0.0), "the death");
        assert!(!g.on_health(0.0), "the death screen repeats the update");
        for t in [100, 200, 300] {
            assert_eq!(g.admit(p(2.0, 2.0), t), Admit::Dead, "no move while dead");
        }
        // the respawn teleport arrives: confirmed, alive, the resync waits two ticks
        g.teleported(400);
        assert!(matches!(g.admit(p(0.5, 0.5), 400), Admit::Wait(_)));
        assert!(matches!(g.admit(p(0.5, 0.5), 500), Admit::Send(_)));
        // the health update that follows the respawn is alive: nothing counted
        assert!(!g.on_health(20.0));
        assert_eq!(g.deaths, 1);
        assert_eq!(g.stats.while_dead, 3);
        // dying again is a second death
        assert!(g.on_health(0.0));
        assert_eq!(g.deaths, 2);
    }

    #[test]
    fn carries_the_remainder_around_corners_without_speeding_or_leaving_the_path() {
        let path = [p(1.5, 0.5), p(2.5, 0.5), p(2.5, 1.5), p(2.5, 2.5)];
        let (mut at, mut next, mut ticks) = (p(0.5, 0.5), 0, 0);
        while next < path.len() {
            let n = advance(at, &path, &mut next, WALK_STEP);
            assert!(at.horiz_dist(n) <= WALK_STEP + 1e-9, "no speeding");
            assert_eq!(n.y, 65.0, "level walking never changes height");
            // on one of the two straight legs
            assert!(
                (n.z - 0.5).abs() < 1e-9 || (n.x - 2.5).abs() < 1e-9,
                "{n:?} left the path"
            );
            at = n;
            ticks += 1;
        }
        assert_eq!(
            ticks,
            (4.0 / WALK_STEP).ceil() as i32,
            "no time lost at the cells in between"
        );
        assert!((at.x - 2.5).abs() < 1e-9 && (at.z - 2.5).abs() < 1e-9);
    }

    #[test]
    fn a_jump_drifts_while_rising_without_entering_the_block_or_speeding() {
        let (from, to) = (p(0.5, 0.5), Vec3::new(1.5, 66.0, 0.5));
        let ticks = jump_ticks(from, to, SPRINT_STEP);
        assert_eq!(
            ticks.len(),
            5,
            "5 ticks in the air plus the landing: {ticks:?}"
        );
        let mut last = from;
        for t in &ticks {
            assert!(last.horiz_dist(*t) <= SPRINT_STEP + 1e-9, "no speeding");
            // the box reaches 0.3 ahead; the block fills x 1..2 below y 66
            assert!(
                t.x + 0.3 <= 1.0 + 1e-9 || t.y >= 66.0,
                "{t:?} is inside the block"
            );
            last = *t;
        }
        assert!((last.x - to.x).abs() < 1e-9 && last.y > to.y);
        assert_eq!(jump_ticks(from, to, WALK_STEP).len(), 6);
    }

    /// Vanilla handleMovePlayer model (docs/RE/movement.md section 2 step 6): distance from the
    /// position at the start of the server tick, squared, against 100 per packet since that tick.
    fn vanilla_violations(sent: &[(u64, Vec3)], start: Vec3) -> usize {
        let (mut good, mut accepted, mut tick, mut n, mut bad) = (start, start, 0u64, 0u32, 0);
        for &(t, p) in sent {
            while t / crate::tick::tick_ms() > tick {
                tick += 1;
                good = accepted;
                n = 0;
            }
            n += 1;
            let k = if n > 5 { 1 } else { n };
            let d2 = (p.x - good.x).powi(2) + (p.y - good.y).powi(2) + (p.z - good.z).powi(2);
            if d2 > 100.0 * f64::from(k) {
                bad += 1;
            } else {
                accepted = p;
            }
        }
        bad
    }

    /// Feed wanted positions at the given times through the guard, waiting as the caller would.
    fn replay(wants: &[(u64, Vec3)], _start: Vec3) -> (Vec<(u64, Vec3)>, MoveGuard) {
        let mut g = MoveGuard::default();
        let mut out: Vec<(u64, Vec3)> = Vec::new();
        let mut clock = 0;
        for &(t, want) in wants {
            clock = clock.max(t);
            loop {
                match g.admit(want, clock) {
                    Admit::Send(p) => {
                        out.push((clock, p));
                        break;
                    }
                    Admit::Wait(ms) => clock += ms,
                    Admit::Dead => break,
                }
            }
        }
        (out, g)
    }

    fn assert_once_per_tick(sent: &[(u64, Vec3)]) {
        for w in sent.windows(2) {
            assert!(
                w[1].0 - w[0].0 >= crate::tick::tick_ms(),
                "two moves within one tick: {w:?}"
            );
        }
    }

    #[test]
    fn a_300ms_lag_spike_never_sends_a_burst_or_a_jump() {
        let start = p(0.0, 0.0);
        // 10 ticks of sprinting, then the decision loop stalls 300 ms and wants 6 steps at once
        let mut wants: Vec<(u64, Vec3)> = (1..=10)
            .map(|i| (i * 50, p(f64::from(i as i32) * 0.28, 0.0)))
            .collect();
        wants.extend((11..=16).map(|i| (800, p(f64::from(i) * 0.28, 0.0))));
        let (sent, g) = replay(&wants, start);
        assert_once_per_tick(&sent);
        assert_eq!(vanilla_violations(&sent, start), 0);
        assert!(g.stats.deferred >= 5, "burst was spread over ticks");
    }

    #[test]
    fn sprint_jump_three_block_fall_and_knockback_pass_the_vanilla_check() {
        let start = Vec3::new(0.0, 70.0, 0.0);
        let mut wants = Vec::new();
        let mut t = 50;
        for dy in [0.42, 0.33, 0.25, 0.0] {
            wants.push((t, Vec3::new(wants.len() as f64 * 0.35, 70.0 + dy, 0.0)));
            t += 50;
        }
        // 3-block fall integrated with gravity
        let (mut y, mut vy): (f64, f64) = (70.0, 0.0);
        for _ in 0..8 {
            vy = (vy - 0.08) * 0.98;
            y = (y + vy).max(67.0);
            wants.push((t, Vec3::new(1.4, y, 0.0)));
            t += 50;
        }
        // knockback 0.8 plus sprint
        wants.push((t, Vec3::new(1.4 + 1.08, 67.0, 0.0)));
        let (sent, _) = replay(&wants, start);
        assert_once_per_tick(&sent);
        assert_eq!(vanilla_violations(&sent, start), 0);
    }

    #[test]
    fn nothing_is_sent_from_death_until_the_respawn_position_is_confirmed() {
        let mut g = MoveGuard::default();
        assert!(matches!(g.admit(p(5.0, 5.0), 0), Admit::Send(_)));
        g.died();
        // the loops keep running from the spot of death for seconds
        for t in (50..3000).step_by(50) {
            assert_eq!(g.admit(p(5.0, 5.0), t), Admit::Dead);
        }
        assert_eq!(g.stats.while_dead, 59);
        // the server placed the bot at spawn 280 blocks away and the teleport was confirmed
        g.teleported(3000);
        assert!(
            matches!(g.admit(p(-274.0, 0.0), 3000), Admit::Wait(_)),
            "the server has not started its tick with the new spot yet"
        );
        assert_eq!(
            g.admit(p(-274.0, 0.0), 3100),
            Admit::Send(p(-274.0, 0.0)),
            "the resync goes after two ticks"
        );
        assert!(
            matches!(g.admit(p(-274.0, 0.0), 3110), Admit::Wait(_)),
            "then one per tick"
        );
    }

    #[test]
    fn a_move_right_after_a_teleport_confirm_is_not_sent_before_the_server_ticks() {
        let mut g = MoveGuard::default();
        let spot = p(300.5, 303.5);
        g.teleported(1000);
        // sent at the confirm instant it is judged from the old spot: 300 blocks, "moved too quickly"
        assert!(matches!(g.admit(spot, 1000), Admit::Wait(_)));
        assert!(matches!(g.admit(spot, 1000 + crate::tick::tick_ms()), Admit::Wait(_)));
        let sent_at = 1000 + 2 * crate::tick::tick_ms();
        assert_eq!(g.admit(spot, sent_at), Admit::Send(spot));
    }

    #[test]
    fn sprint_is_within_vanilla_sprint_speed() {
        let per_second = SPRINT_STEP * 20.0;
        assert!(per_second <= 5.612);
    }
}
