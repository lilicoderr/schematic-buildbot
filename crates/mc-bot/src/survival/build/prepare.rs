//! Everything checked before the first block is touched: the items, the site and the chests.

use super::needs::{check, needs_from, Needs, Shortfall, Stock, SCAFFOLD_ITEMS};
use super::state::Saved;
use super::supply::{carried, look_into, reachable};
use crate::exec_repair::Offset;
use crate::plan::{Plan, Step};
use crate::survival::act::error::{fail, Result};
use crate::survival::act::Hands;
use crate::world::BlockPos;

pub struct Ready {
    pub from: usize,
    pub off: Offset,
    pub scaffold: String,
    pub needs: Needs,
}

pub enum Prepared {
    Ready(Ready),
    /// Nothing was placed: this is the whole list of what is short.
    Short(Vec<Shortfall>),
}

/// World cells the plan puts something into.
pub fn filled_cells(plan: &Plan, off: Offset) -> Vec<BlockPos> {
    let cell = |st: &Step| match st {
        Step::Place { pos, .. } | Step::Support { pos, .. } | Step::Auto { pos, .. } => Some(off.pos(*pos)),
        Step::Pillar((x, y, z)) => Some(off.pos(BlockPos::new(*x, *y, *z))),
        _ => None,
    };
    plan.steps.iter().filter_map(cell).collect()
}

/// A fresh build needs every cell it fills to be loaded and free.
fn site_is_clear(h: &Hands, cells: &[BlockPos]) -> Result<()> {
    for &c in cells {
        match h.block_name(c) {
            None => return fail(format!("the build site at {c:?} is not loaded: stand closer")),
            Some(n) if h.is_solid(c) => return fail(format!("the build site is not clear: {n} at {c:?}")),
            _ => {}
        }
    }
    Ok(())
}

pub fn prepare(h: &mut Hands, plan: &Plan, chests: &[BlockPos], forced: Option<&str>, saved: Option<Saved>) -> Result<Prepared> {
    let from = saved.map_or(0, |s| s.steps_done.min(plan.steps.len()));
    let off = saved.map_or_else(|| Offset::between(plan.header.start, h.cell()), |s| s.off);
    let tables = h.client.ver.tables;
    let needs = needs_from(plan, from, &|i| tables.item_id(i).is_some());
    if !needs.unsupported.is_empty() {
        return fail(format!("survival cannot build these from single items: {}", needs.unsupported.join(", ")));
    }
    let cells = filled_cells(plan, off);
    if let Some(c) = chests.iter().find(|c| cells.contains(c)) {
        return fail(format!("the chest at {c:?} stands where the blueprint goes"));
    }
    if from == 0 {
        site_is_clear(h, &cells)?;
    }
    let home = h.cell();
    let mut stock: Stock = carried(h);
    // resumed high up with no way to a chest and back: go on with what is carried, and let the
    // steps themselves stop the run if something runs out
    if from > 0 && chests.iter().any(|&c| reachable(h, c).is_none()) {
        let held = SCAFFOLD_ITEMS.into_iter().find(|i| stock.contains_key(*i)).unwrap_or(SCAFFOLD_ITEMS[0]);
        let scaffold = forced.unwrap_or(held).to_string();
        return Ok(Prepared::Ready(Ready { from, off, scaffold, needs }));
    }
    for &chest in chests {
        look_into(h, chest, &mut stock)?;
    }
    super::supply::go_to(h, home)?;
    Ok(match check(&needs, &stock, forced) {
        Ok(scaffold) => Prepared::Ready(Ready { from, off, scaffold, needs }),
        Err(short) => Prepared::Short(short),
    })
}
