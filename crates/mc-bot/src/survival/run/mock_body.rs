//! The mock as a [`Body`].

use super::body::{soft, Body, CraftJob, Res, SmeltJob};
use super::ground::{carries, passable};
use super::mock::Mock;
use super::safety::at;
use crate::nav::{cell_feet, Cell};
use crate::survival::act::terrain::visible_face;
use crate::survival::plan::Inventory;
use crate::world::{eye_to_box, BlockPos, Vec3, EYE_HEIGHT};

impl Body for Mock {
    fn feet(&self) -> Cell {
        self.feet
    }
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        let near = (p.x - self.feet.0).abs() <= 64 && (p.z - self.feet.2).abs() <= 64;
        near.then(|| self.get(p))
    }
    fn carried(&self) -> Inventory {
        self.inv.clone()
    }
    fn free_slots(&self) -> usize {
        let used: usize = self.inv.items.values().map(|n| (*n as usize).div_ceil(64)).sum();
        self.slots.saturating_sub(used + self.inv.tools.len())
    }
    fn food(&self) -> i32 {
        20
    }
    fn step(&mut self, to: Cell) -> Res<()> {
        let (dx, dy, dz) = (to.0 - self.feet.0, to.1 - self.feet.1, to.2 - self.feet.2);
        assert!(dx.abs() + dz.abs() == 1 && (-6..=1).contains(&dy), "illegal step {:?} -> {to:?}", self.feet);
        if !self.standable(to) {
            return soft(format!("cannot stand at {to:?}"));
        }
        self.feet = to;
        Ok(())
    }
    fn can_reach(&self, p: BlockPos) -> bool {
        let feet = cell_feet(self.feet);
        let eye = Vec3::new(feet.x, feet.y + EYE_HEIGHT, feet.z);
        let solid = |q: BlockPos| !passable(self.get(q));
        eye_to_box(feet, p) <= 4.5 && visible_face(&solid, eye, p).is_some()
    }
    fn swim_up(&mut self) -> Res<()> {
        assert_eq!(self.get(at(self.feet)), "water", "swam in air");
        self.feet.1 += 1;
        Ok(())
    }
    fn dig(&mut self, p: BlockPos) -> Res<()> {
        self.dig_rules(p)
    }
    fn bridge(&mut self, item: &str, floor: BlockPos) -> Res<()> {
        self.put(item, floor)
    }
    fn pillar(&mut self, item: &str) -> Res<()> {
        let under = at(self.feet);
        if !passable(self.get(at((self.feet.0, self.feet.1 + 2, self.feet.2)))) {
            return soft("no head room");
        }
        self.put(item, under)?;
        self.feet.1 += 1;
        Ok(())
    }
    fn place_nearby(&mut self, item: &str) -> Res<BlockPos> {
        let (x, y, z) = self.feet;
        let spot = [(2, 0), (0, 2), (-2, 0), (0, -2), (1, 0), (0, 1), (-1, 0), (0, -1)].iter()
            .map(|d| BlockPos::new(x + d.0, y, z + d.1))
            .find(|p| passable(self.get(*p)) && carries(self.get(p.below())) && self.can_reach(p.below()));
        let Some(p) = spot else { return soft("no room") };
        self.put(item, p)?;
        Ok(p)
    }
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()> {
        let here = cell_feet(self.feet);
        let (got, left): (Vec<_>, Vec<_>) = std::mem::take(&mut self.drops)
            .into_iter()
            .partition(|d| (items.is_empty() || items.contains(&d.1)) && here.dist(d.0.center()) <= radius);
        self.drops = left;
        for (_, item) in got {
            self.inv.add(item, 1, None);
        }
        Ok(())
    }
    fn craft(&mut self, job: &CraftJob, table: Option<BlockPos>) -> Res<()> {
        let wide = job.rows.len() > 2 || job.rows.iter().any(|r| r.len() > 2);
        match table {
            Some(p) => assert!(self.get(p) == "crafting_table" && self.can_reach(p), "no table in reach"),
            None => assert!(!wide, "{} needs a table", job.output),
        }
        for item in job.rows.iter().flatten().filter(|i| !i.is_empty()) {
            self.take(item, job.times)?;
        }
        let per = if job.output.ends_with("_planks") || job.output == "stick" { 4 } else { 1 };
        self.inv.add(&job.output, per * job.times, None);
        Ok(())
    }
    fn smelt(&mut self, furnace: BlockPos, job: &SmeltJob) -> Res<()> {
        assert!(self.get(furnace) == "furnace" && self.can_reach(furnace), "no furnace in reach");
        self.take(&job.input, job.count)?;
        self.take(&job.fuel, job.fuel_count)?;
        self.inv.add(&job.output, job.count, None);
        Ok(())
    }
    fn deposit(&mut self, chest: BlockPos, items: &[(String, u32)]) -> Res<Vec<(String, u32)>> {
        for (item, n) in items {
            self.take(item, *n)?;
            *self.chests.entry(chest).or_default().entry(item.clone()).or_default() += n;
        }
        Ok(items.to_vec())
    }
    fn withdraw(&mut self, chest: BlockPos, item: &str, count: u32) -> Res<u32> {
        let held = self.chests.entry(chest).or_default().entry(item.into()).or_default();
        let n = count.min(*held);
        *held -= n;
        self.inv.add(item, n, None);
        Ok(n)
    }
    fn toss(&mut self, item: &str, count: u32) -> Res<u32> {
        let n = count.min(self.inv.items.get(item).copied().unwrap_or(0));
        self.take(item, n)?;
        Ok(n)
    }
    fn eat(&mut self) -> Res<()> {
        soft("no food")
    }
    fn respawn(&mut self) -> Res<()> {
        self.feet = (0, 64, 0);
        // everything carried drops at the place of death
        self.inv = Inventory::default();
        Ok(())
    }
    fn rest(&mut self, _millis: u64) -> Res<()> {
        Ok(())
    }
}
