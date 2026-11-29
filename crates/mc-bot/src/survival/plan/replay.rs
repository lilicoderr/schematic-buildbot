//! Test helper: executes a plan on a virtual inventory and checks that every step is possible.

use super::data::{Data, RecipeKind};
use super::graph::{Action, SurvivalPlan};
use super::inventory::Inventory;
use super::tools;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct World {
    items: BTreeMap<String, u32>,
    tools: Vec<(String, u32)>,
}

impl World {
    pub fn count(&self, item: &str) -> u32 {
        self.items.get(item).copied().unwrap_or(0) + self.tools.iter().filter(|t| t.0 == item).count() as u32
    }

    fn add(&mut self, item: &str, n: u32) {
        if tools::tool_of(item).is_some() {
            self.tools.extend((0..n).map(|_| (item.to_string(), Data::get().durability(item))));
        } else {
            *self.items.entry(item.into()).or_default() += n;
        }
    }

    fn consume(&mut self, item: &str, n: u32) -> Result<(), String> {
        for _ in 0..n {
            if let Some(i) = self.tools.iter().position(|t| t.0 == item) {
                self.tools.remove(i);
                continue;
            }
            let have = self.items.get_mut(item).filter(|h| **h > 0).ok_or(format!("no {item}"))?;
            *have -= 1;
        }
        Ok(())
    }

    /// Spends `uses` durability on tools at least as good as `wanted`, the lowest tier first.
    fn wear(&mut self, wanted: &str, mut uses: u32) -> Result<(), String> {
        let (kind, tier, _) = tools::tool_of(wanted).ok_or(format!("not a tool: {wanted}"))?;
        let mut order: Vec<(u8, usize)> = (0..self.tools.len())
            .filter_map(|i| tools::tool_of(&self.tools[i].0).filter(|t| t.0 == kind && t.1 >= tier).map(|t| (t.1, i)))
            .collect();
        order.sort();
        if order.iter().all(|o| self.tools[o.1].1 == 0) {
            return Err(format!("no usable {wanted}"));
        }
        for (_, i) in order {
            let n = self.tools[i].1.min(uses);
            self.tools[i].1 -= n;
            uses -= n;
        }
        (uses == 0).then_some(()).ok_or(format!("{wanted} wears out, {uses} short"))
    }
}

fn recipe_exists(item: &str, per: u32, inputs: &[(String, u32)], craft: bool, table: bool) -> bool {
    Data::get().recipes.get(item).into_iter().flatten().any(|r| {
        let kind = match r.kind {
            RecipeKind::Craft { grid } => craft && (grid > 2) == table,
            _ => !craft,
        };
        kind && r.count == per
            && r.ingredients.len() == inputs.len()
            && r.ingredients.iter().zip(inputs).all(|(i, (name, n))| i.count == *n && i.options.contains(&name.as_str()))
    })
}

pub fn replay(plan: &SurvivalPlan, have: &Inventory) -> Result<World, String> {
    let data = Data::get();
    let mut w = World { items: have.items.clone(), tools: have.tools.clone() };
    for (index, task) in plan.tasks.iter().enumerate() {
        let fail = |e: String| format!("task {} {:?}: {e}", index + 1, task.action);
        if task.id != index || task.deps.iter().any(|&d| d >= index) {
            return Err(fail("bad id or dependency order".into()));
        }
        let station = |w: &World, s: &str| (w.count(s) > 0).then_some(()).ok_or(fail(format!("no {s}")));
        match &task.action {
            Action::Gather { blocks, breaks, tool, .. } => {
                if let Some(t) = tool {
                    let solid = data.blocks[blocks[0].as_str()].hardness > 0.0;
                    w.wear(&t.item, if solid { *breaks } else { 0 }).map_err(fail)?;
                }
                let held = tool.as_ref().map(|t| t.item.as_str());
                for b in blocks {
                    if !tools::can_harvest(b, &data.blocks[b.as_str()], held) {
                        return Err(fail(format!("{b} drops nothing with {held:?}")));
                    }
                }
            }
            Action::Hunt { .. } => {}
            Action::Craft { item, per_craft, times, table, inputs, .. } => {
                if !recipe_exists(item, *per_craft, inputs, true, *table) {
                    return Err(fail("no such recipe".into()));
                }
                if *table {
                    station(&w, "crafting_table")?;
                }
                for (i, n) in inputs {
                    w.consume(i, n * times).map_err(fail)?;
                }
            }
            Action::Smelt { count, input, fuel, fuel_count, .. } => {
                station(&w, "furnace")?;
                if u64::from(data.fuels[fuel.as_str()]) * u64::from(*fuel_count) < 200 * u64::from(*count) {
                    return Err(fail("not enough fuel".into()));
                }
                w.consume(input, *count).map_err(fail)?;
                w.consume(fuel, *fuel_count).map_err(fail)?;
            }
            Action::Smith { count, inputs, .. } => {
                station(&w, "smithing_table")?;
                for (i, n) in inputs {
                    w.consume(i, n * count).map_err(fail)?;
                }
            }
            Action::Manual { inputs, .. } => {
                for (i, n) in inputs {
                    w.consume(i, *n).map_err(fail)?;
                }
            }
        }
        let (item, n) = task.action.output();
        w.add(item, n);
    }
    Ok(w)
}
