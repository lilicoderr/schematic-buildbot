//! Craft and smelt tasks.

use super::body::{soft, Body, CraftJob, Res, SmeltJob};
use super::ctx::Run;
use super::grid::{cells, fill};
use super::wood::{Woods, SPECIES};

impl<B: Body> Run<B> {
    /// Fetch from chests what is missing to carry `count` of one of `names`.
    pub fn have_ready(&mut self, names: &[String], count: u32) -> Res<()> {
        for name in names {
            let carried: u32 = names.iter().map(|n| self.body.count(n)).sum();
            if carried >= count {
                break;
            }
            self.fetch(name, count - carried)?;
        }
        Ok(())
    }

    pub fn craft_task(
        &mut self,
        woods: &Woods,
        item: &str,
        times: u32,
        table: bool,
        inputs: &[(String, u32)],
        pattern: Option<&str>,
    ) -> Res<()> {
        for (input, per) in inputs {
            self.have_ready(&woods.names(input), per * times)?;
        }
        let shape = cells(pattern, inputs, table);
        let mut left = times;
        while left > 0 {
            self.upkeep()?;
            let carried = self.body.carried().items;
            let names = |i: usize| woods.names(&inputs[i].0);
            // planks keep the wood of the log they are cut from
            let planks = item == "oak_planks" && inputs.len() == 1;
            let limit = if planks { left.min(16) } else { left };
            let Some((rows, batch)) = fill(&shape, &names, &carried, limit) else {
                return soft(format!("ingredients for {item} are missing"));
            };
            let output = match rows.iter().flatten().find_map(|n| SPECIES.iter().find(|s| *n == format!("{s}_log"))) {
                Some(s) if planks => format!("{s}_planks"),
                _ => item.to_string(),
            };
            let at = if table { Some(self.station("crafting_table")?) } else { None };
            self.body.craft(&CraftJob { rows, output, times: batch }, at)?;
            left -= batch;
        }
        Ok(())
    }

    pub fn smelt_task(
        &mut self,
        woods: &Woods,
        item: &str,
        count: u32,
        input: &str,
        fuel: &str,
        fuel_count: u32,
    ) -> Res<()> {
        self.have_ready(&woods.names(input), count)?;
        self.have_ready(&woods.names(fuel), fuel_count)?;
        let pick = |run: &Self, wanted: &str, need: u32| {
            let names = woods.names(wanted);
            names.into_iter().find(|n| run.body.count(n) >= need)
        };
        let mut left = count;
        while left > 0 {
            self.upkeep()?;
            let batch = left.min(64);
            let burn = (u64::from(fuel_count) * u64::from(batch)).div_ceil(u64::from(count)) as u32;
            let (Some(input), Some(fuel)) = (pick(self, input, batch), pick(self, fuel, burn)) else {
                return soft(format!("not enough {input} or {fuel} to smelt {item}"));
            };
            let at = self.station("furnace")?;
            let job = SmeltJob { input, output: item.to_string(), count: batch, fuel, fuel_count: burn };
            self.body.smelt(at, &job)?;
            left -= batch;
        }
        Ok(())
    }
}
