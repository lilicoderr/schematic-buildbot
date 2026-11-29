//! Mine blocks of some kinds until the inventory holds enough of their drop.

use super::error::{fail, Result};
use super::safety::{gather_refusal, tree_refusal};
use super::session::Hands;
use crate::survival::run::body::Body;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// How far (blocks) targets are searched and drops are fetched.
const SEARCH: i32 = 32;
const DROP_RADIUS: f64 = 8.0;
/// Longest one [`Hands::gather`] call may run.
const LIMIT: Duration = Duration::from_secs(600);

impl Hands {
    /// Break `blocks` and pick up `drop` until the inventory holds `target` of it.
    /// Returns the number of blocks broken. Fails when no further block can be reached.
    pub fn gather(&mut self, blocks: &[&str], drop: &str, target: i32) -> Result<u32> {
        let id = self.item_id(drop)?;
        let mut failed = HashSet::new();
        let mut broken = 0;
        let mut last_error = String::from("none in the loaded area");
        // a hard bound, whatever the server does: rounds and wall-clock time
        let rounds = target.max(1) as u32 * 6 + 32;
        let deadline = Instant::now() + LIMIT;
        for round in 0.. {
            if self.inv.count(id) >= target {
                break;
            }
            if round >= rounds || Instant::now() >= deadline {
                return fail(format!("gave up gathering {drop} at {}/{target} after {round} rounds", self.inv.count(id)));
            }
            self.alive()?;
            // drops left lying around come first
            if !self.drops.near(self.client.feet, DROP_RADIUS, &[id]).is_empty()
                && self.collect(&[id], DROP_RADIUS, Duration::from_secs(10))? > 0
            {
                continue;
            }
            let found = self.find_blocks(blocks, SEARCH, 64);
            let mut dug = false;
            // natural blocks only, and nothing protected or near somebody's building
            let kept = |p| self.protected.contains(&p) || self.placed.contains(&p);
            let mut refused = None;
            let untried: Vec<_> = found
                .into_iter()
                .filter(|p| !failed.contains(p))
                .filter(|&p| match gather_refusal(&|q| Body::block(self, q), &kept, p)
                    .or_else(|| tree_refusal(&|q| Body::block(self, q), p))
                {
                    Some(why) => {
                        refused = Some(why);
                        false
                    }
                    None => true,
                })
                .take(24)
                .collect();
            if let Some(why) = refused.filter(|_| untried.is_empty()) {
                last_error = why;
            }
            for pos in untried {
                match self.mine(pos) {
                    Ok(_) => {
                        broken += 1;
                        dug = true;
                        self.collect(&[id], DROP_RADIUS, Duration::from_secs(10))?;
                        break;
                    }
                    Err(e) => {
                        self.alive()?;
                        last_error = e.to_string();
                        failed.insert(pos);
                    }
                }
            }
            if !dug {
                return fail(format!("cannot get more {drop} ({}/{target}): {last_error}", self.inv.count(id)));
            }
            if broken > target as u32 * 4 + 16 {
                return fail(format!("broke {broken} blocks without getting {target} {drop}"));
            }
        }
        Ok(broken)
    }
}
