//! Craft and smelt tasks.

use super::body::{soft, Body, CraftJob, Res, SmeltJob};
use super::ctx::{Progress, Run};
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
        let mut watch = Progress::new(self.body.feet(), self.body.count(item));
        while left > 0 {
            self.upkeep()?;
            if self.stalled(&mut watch, self.body.feet(), self.body.count(item), &format!("craft:{item}")) {
                return soft(format!("crafting {item}: no progress"));
            }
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
            let grid = format!("{rows:?}");
            let before = self.body.count(&output);
            self.body.craft(&CraftJob { rows, output: output.clone(), times: batch }, at)?;
            let made = self.body.count(&output).saturating_sub(before);
            let carried = self.body.carried();
            let planks: u32 = carried.items.iter().filter(|(k, _)| k.ends_with("_planks")).map(|(_, n)| *n).sum();
            self.say(format!(
                "craft {output} x{batch}: made {made}, sticks {}, planks {planks}, table {}, grid {grid}",
                carried.items.get("stick").copied().unwrap_or(0),
                at.is_some()
            ));
            // a craft that puts nothing in the bag is a failure of this attempt, never a success:
            // it used to count as done, and the same task came round again without a word
            if made == 0 {
                return soft(format!("crafted no {output}: the bag did not grow (grid {grid})"));
            }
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
        let mut left = count;
        let mut watch = Progress::new(self.body.feet(), self.body.count(item));
        while left > 0 {
            self.upkeep()?;
            if self.stalled(&mut watch, self.body.feet(), self.body.count(item), &format!("smelt:{item}")) {
                return soft(format!("smelting {item}: no progress"));
            }
            let mut batch = left.min(64);
            let burn = |b: u32| (u64::from(fuel_count) * u64::from(b)).div_ceil(u64::from(count)) as u32;
            let input_name = woods.names(input).into_iter().find(|n| self.body.count(n) >= batch);
            // the fuel may be spread over several woods: burn the one there is most of, in
            // as big a batch as it lasts for
            let fuel_name = woods.names(fuel).into_iter().max_by_key(|n| self.body.count(n));
            let (Some(input), Some(fuel)) = (input_name, fuel_name) else {
                return soft(format!("not enough {input} or {fuel} to smelt {item}"));
            };
            batch = fuel_batch(self.body.count(&fuel), count, fuel_count, batch);
            if batch == 0 {
                return soft(format!("not enough {input} or {fuel} to smelt {item}"));
            }
            let burn = burn(batch);
            let at = self.station("furnace")?;
            let job = SmeltJob { input, output: item.to_string(), count: batch, fuel, fuel_count: burn };
            self.body.smelt(at, &job)?;
            left -= batch;
        }
        Ok(())
    }
}

/// How many of `batch` items `have` fuel gets through, when `fuel_count` fuel goes for `count`.
pub(super) fn fuel_batch(have: u32, count: u32, fuel_count: u32, batch: u32) -> u32 {
    let burn = |b: u64| (u64::from(fuel_count) * b).div_ceil(u64::from(count));
    (1..=u64::from(batch)).rev().find(|&b| burn(b) <= u64::from(have)).map_or(0, |b| b as u32)
}

#[cfg(test)]
mod fuel_tests {
    use super::fuel_batch;

    #[test]
    fn a_smaller_batch_is_smelted_when_one_wood_does_not_last() {
        // 26 ingots want 18 logs; one kind has 9: 13 ingots
        assert_eq!(fuel_batch(9, 26, 18, 26), 13);
        assert_eq!(fuel_batch(18, 26, 18, 26), 26);
        assert_eq!(fuel_batch(0, 26, 18, 26), 0);
    }
}
