//! The site survey of a cooperative build. What all parts need is surveyed as one area; every bot
//! reads the columns of its own strip (the strips cover the world, and a bot waiting at its start
//! cell has the chunks of its strip loaded). Nobody places a block before the merged findings
//! have been judged.

use super::MultiPlan;
use crate::exec_repair::Offset;
use crate::extras::Extras;
use crate::nav::Cell;
use crate::survey::{self, Area};
use std::path::PathBuf;

/// The file of `bot`'s part of phase `k` (0-based) in the state folder.
pub fn part_file(dir: &std::path::Path, k: usize, bot: usize, ext: &str) -> PathBuf {
    dir.join(format!("phase{}-bot{bot}.{ext}", k + 1))
}

/// Everything all parts need of the world at `off`. `saved(phase, bot)` gives the last saved step
/// of a part an earlier run started, with the scaffold it left outside the plan.
pub fn area(multi: &MultiPlan, off: Offset, saved: &dyn Fn(usize, usize) -> Option<(usize, Vec<Cell>)>) -> Result<Area, String> {
    let mut all: Option<Area> = None;
    for (k, phase) in multi.phases.iter().enumerate() {
        let standing = multi.standing_before(k);
        for part in phase {
            let (step, extras) = saved(k, part.bot).map_or((None, Vec::new()), |(s, e)| (Some(s), e));
            let one = survey::area_after(&part.plan, off, step, &extras, &standing).map_err(|e| format!("phase {} bot {}: {e}", k + 1, part.bot + 1))?;
            match &mut all {
                Some(all) => all.merge(one),
                None => all = Some(one),
            }
        }
    }
    all.ok_or_else(|| "the plan has no parts".into())
}

/// The scaffold the part's extras file records.
pub fn saved_extras(file: PathBuf) -> Vec<Cell> {
    Extras::open(Some(file), true).cells.iter().copied().collect()
}
