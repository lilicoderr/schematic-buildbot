//! Looking further when nothing is in sight: over land in a growing spiral, or underground by
//! digging stairs to the ore's level and then tunnelling in a serpentine.

use super::body::{soft, Body, Fail, Res};
use super::ctx::Run;
use super::moves::{moves, Kind};
use std::collections::HashSet;

const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
const TUNNEL: u32 = 24;
const SIDE: u32 = 5;
const STEPS_PER_CALL: u32 = 6;

impl Explorer {
    /// Turn the search direction half a turn (a stalled walk tries the other way round).
    pub(super) fn turn_back(&mut self) {
        self.dir = (self.dir + 2) % 4;
    }
}

#[derive(Debug, Default, Clone)]
pub struct Explorer {
    pub(super) waypoint: i32,
    pub(super) hinted: bool,
    /// The Nether enderman search (see `nether::search::seek_enders`).
    pub(super) nether: crate::survival::nether::search::EnderSearch,
    dir: usize,
    leg: u32,
    /// Left of the sideways connector between two tunnels.
    side: u32,
    /// The direction of the next long tunnel after the connector.
    next: usize,
}

/// The n-th point (from 1) of a square spiral on the unit grid.
pub fn spiral(n: i32) -> (i32, i32) {
    let (mut x, mut z, mut dir, mut len, mut walked) = (0, 0, 0usize, 1, 0);
    for _ in 0..n {
        x += DIRS[dir].0;
        z += DIRS[dir].1;
        walked += 1;
        if walked == len {
            walked = 0;
            dir = (dir + 1) % 4;
            len += i32::from(dir % 2 == 0);
        }
    }
    (x, z)
}

/// The height worth mining at for a block, if it is found underground.
pub fn mining_level(block: &str) -> Option<i32> {
    let ore = block.strip_prefix("deepslate_").unwrap_or(block);
    Some(match ore {
        "coal_ore" | "copper_ore" => 48,
        "iron_ore" => 16,
        "lapis_ore" => 0,
        "gold_ore" => -16,
        "redstone_ore" | "diamond_ore" => -54,
        "emerald_ore" => 100,
        "stone" | "cobblestone" | "granite" | "diorite" | "andesite" => 40,
        "deepslate" | "tuff" => -8,
        _ => return None,
    })
}

impl<B: Body> Run<B> {
    /// A few steps of stairs down to `level`, or of tunnel once there.
    pub fn explore_underground(&mut self, explorer: &mut Explorer, level: i32) -> Res<()> {
        self.depth_gate(level)?;
        if !super::care::may_dig_down(self.body.health()) {
            return soft("too hurt to dig down or explore caves");
        }
        let armed = super::gear_pick::best_sword(&self.body.carried()).is_some();
        if !super::care::may_go_out(self.body.is_night(), armed) {
            self.body.rest(1000)?;
            return soft("no sword: not mining out at night");
        }
        let low = self.body.feet().1 - 1;
        if !super::care::may_descend_to(low.min(level), armed) {
            return soft("no sword: not going below y 50");
        }
        if super::care::eat_before_descent(level, self.body.food()) {
            self.eat_up()?;
        }
        let mut taken = 0;
        let mut turns = 0;
        let mut seen = HashSet::new();
        while taken < STEPS_PER_CALL {
            self.upkeep()?;
            let (x, y, z) = self.body.feet();
            let stairs = y > level + 1;
            if !stairs && explorer.leg >= TUNNEL {
                explorer.leg = 0;
                explorer.side = SIDE;
                explorer.next = (explorer.dir + 2) % 4;
                explorer.dir = (explorer.dir + 1) % 4;
            }
            let (dx, dz) = DIRS[explorer.dir];
            let to = (x + dx, y - i32::from(stairs), z + dz);
            let gear = self.gear();
            let way = {
                let body = &self.body;
                let view = |p| body.block(p);
                let mut all = moves(&view, &gear, (x, y, z)).into_iter();
                // going down: only the stair that keeps two solid, dry blocks below (never straight down)
                let down_ok = !stairs || super::vein::stair_down(&view, (x, y, z), (dx, dz)).is_some();
                all.find(|m| m.to == to && down_ok && matches!(m.kind, Kind::Walk | Kind::Down | Kind::Bridge))
            };
            let done = match way {
                Some(step) if seen.insert(step.to) => match self.do_move(&step) {
                    Ok(()) => true,
                    Err(Fail::Soft(why)) => {
                        if std::env::var_os("SURVIVAL_DIAG").is_some() {
                            self.say(format!("DIAG move to {:?} failed: {why}", step.to));
                        }
                        false
                    }
                    Err(e) => return Err(e),
                },
                _ => false,
            };
            if !done {
                if std::env::var_os("SURVIVAL_DIAG").is_some() {
                    let body = &self.body;
                    let ahead = crate::world::BlockPos::new(to.0, to.1, to.2);
                    let rules = self.rules();
                    let safe = super::safety::safe_to_dig(&|p| body.block(p), &rules, ahead);
                    let own = |q| rules.own.contains(&q);
                    let why = (super::structure::built_near(&|p| body.block(p), &own, ahead), super::protect::near_crafted(&|p| body.block(p), &rules, ahead), rules.may_dig_in(ahead));
                    let mut signs = Vec::new();
                    for dx in -6..=6 { for dy in -4..=4 { for dz in -6..=6 {
                        let q = crate::world::BlockPos::new(ahead.x + dx, ahead.y + dy, ahead.z + dz);
                        if let Some(n) = body.block(q).filter(|n| super::structure::sign_of_people(n)) { signs.push((q.x, q.y, q.z, n)); }
                    } } }
                    let listed: Vec<_> = moves(&|p| body.block(p), &self.gear(), (x, y, z)).iter().map(|m| (m.to, format!("{:?}", m.kind), m.digs.len())).collect();
                    let head = body.block(crate::world::BlockPos::new(to.0, to.1 + 1, to.2));
                    let head_safe = super::safety::safe_to_dig(&|p| body.block(p), &rules, crate::world::BlockPos::new(to.0, to.1 + 1, to.2));
                    let note = format!("DIAG moves {listed:?} head {head:?} {head_safe} tools {:?}; why {why:?} own {} signs {:?}", self.gear().tools, rules.own.len(), &signs[..signs.len().min(3)]);
                    let name = body.block(ahead);
                    self.say(note);
                    self.say(format!("DIAG explore: no step from {:?} to {to:?}; block {name:?} safe_to_dig {safe}", (x, y, z)));
                }
                // water, lava, gravel or a cave ahead: another way
                explorer.dir = (explorer.dir + 1) % 4;
                explorer.side = 0;
                turns += 1;
                if turns > 4 {
                    return if taken > 0 { Ok(()) } else { soft("no safe way to mine on from here") };
                }
                continue;
            }
            taken += 1;
            self.lit_tunnel();
            if !stairs && explorer.side > 0 {
                explorer.side -= 1;
                if explorer.side == 0 {
                    explorer.dir = explorer.next;
                }
            } else if !stairs {
                explorer.leg += 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spiral_grows_outwards() {
        let points: Vec<_> = (1..=8).map(spiral).collect();
        assert_eq!(points, [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)]);
    }
}
