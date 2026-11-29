//! Repair of a cooperative build when a bot drops out: what already stands is read from how
//! far every plan got, and the blocks still missing (including the dropped bot's) are cut again
//! among the bots that are left, as a fresh cooperative plan on top of the standing blocks.
//!
//! The new plan starts from a quiet world: the survivors have taken their scaffold down again
//! (the runner's undo does that when it resumes) and no bot is mid-step.

use super::{partition, placed_by, MultiPlan, MAX_BOTS};
use crate::schematic::Schematic;
use crate::world::BlockPos;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Repaired {
    /// The plan for the rest; bot `i` of it is the original bot `survivors[i]`.
    pub multi: MultiPlan,
    pub survivors: Vec<usize>,
}

/// The blocks standing when part `i` of phase `k` has done `done[k][i]` steps (a missing entry
/// means no steps).
pub fn standing_after(multi: &MultiPlan, done: &[Vec<usize>]) -> Vec<(BlockPos, String)> {
    let steps = |k: usize, i: usize| done.get(k).and_then(|d| d.get(i)).copied().unwrap_or(0);
    let mut out = Vec::new();
    for (k, phase) in multi.phases.iter().enumerate() {
        for (i, part) in phase.iter().enumerate() {
            let n = steps(k, i).min(part.plan.steps.len());
            let mut prefix = part.plan.clone();
            prefix.steps.truncate(n);
            out.extend(placed_by(&prefix));
        }
    }
    out
}

/// The schematic blocks `standing` does not cover; a block standing in another state is an error.
fn missing(schem: &Schematic, origin: (i32, i32, i32), standing: &[(BlockPos, String)]) -> Result<Schematic, String> {
    let have: HashMap<BlockPos, &str> = standing.iter().map(|(p, s)| (*p, s.as_str())).collect();
    let mut blocks = Vec::new();
    for b in &schem.blocks {
        let at = BlockPos::new(origin.0 + b.pos.x, origin.1 + b.pos.y, origin.2 + b.pos.z);
        match have.get(&at) {
            None => blocks.push(b.clone()),
            Some(s) if *s == b.state_string() => {}
            Some(s) => return Err(format!("{at:?} stands as {s} but the schematic wants {}", b.state_string())),
        }
    }
    Ok(Schematic { name: schem.name.clone(), blocks })
}

/// Re-split the rest of the build among `survivors` (original bot numbers). If that many strips
/// cannot be cut (little work left), fewer bots are used; the others simply wait.
pub fn resplit(
    schem: &Schematic,
    origin: (i32, i32, i32),
    protocol: i32,
    standing: &[(BlockPos, String)],
    survivors: &[usize],
    say: &mut dyn FnMut(&str),
) -> Result<Repaired, String> {
    if survivors.is_empty() {
        return Err("no bot is left to finish the build".into());
    }
    let rest = missing(schem, origin, standing)?;
    if rest.blocks.is_empty() {
        return Ok(Repaired { multi: MultiPlan { bots: 0, phases: Vec::new() }, survivors: Vec::new() });
    }
    let mut last = String::new();
    for n in (1..=survivors.len().min(MAX_BOTS)).rev() {
        match partition::partition_from(&rest, origin, protocol, n, standing, say) {
            Ok(multi) => return Ok(Repaired { multi, survivors: survivors[..n].to_vec() }),
            Err(e) => {
                say(&format!("repair with {n} bot(s) failed: {e}"));
                last = e;
            }
        }
    }
    Err(last)
}

#[cfg(test)]
#[path = "repair_tests.rs"]
mod tests;
