//! From wherever gathering left things to the building site. The build can only restock from
//! chests it can walk to and back, so what lies in chests far away is hauled over: as much as
//! fits, then put into a chest beside the site, until the rest can be carried.

use super::Job;
use crate::nav::Cell;
use crate::survival::act::tables::max_stack;
use crate::survival::build::needs::Stock;
use crate::survival::run::{Body, Res, Run};
use crate::survival::run::body::soft;
use crate::world::BlockPos;

/// A chest this close to the site (walking distance on the flat, and height) supplies the build.
const NEAR: i32 = 20;
const NEAR_HEIGHT: i32 = 4;
/// Slots left free while loading, for what walking picks up.
const KEEP_FREE: usize = 2;
const TRIPS: usize = 40;
/// How far from the site, away from the build, a new supply chest goes.
const DEPOT_GAP: i32 = 6;

pub fn near(site: Cell, chest: Cell) -> bool {
    (chest.0 - site.0).abs() + (chest.2 - site.2).abs() <= NEAR && (chest.1 - site.1).abs() <= NEAR_HEIGHT
}

/// A cell beyond the site, seen from the build: chests placed around it stay clear of the build.
pub fn depot(job: &Job) -> Cell {
    let (x, y, z) = job.site;
    let (min, max) = (job.footprint.min, job.footprint.max);
    let away = if z < min.1 {
        (0, -1)
    } else if z > max.1 {
        (0, 1)
    } else if x < min.0 {
        (-1, 0)
    } else {
        (1, 0)
    };
    (x + away.0 * DEPOT_GAP, y, z + away.1 * DEPOT_GAP)
}

impl<B: Body> Run<B> {
    fn stored_where(&self, item: &str, which: &dyn Fn(Cell) -> bool) -> u32 {
        self.state.chests.iter().filter(|c| which(c.0)).filter_map(|c| c.1.get(item)).sum()
    }

    /// What the build can count on: carried, and stored beside the site.
    pub fn on_site(&self, job: &Job) -> Stock {
        let inv = self.body.carried();
        let mut stock: Stock = inv.items.clone();
        for (tool, _) in &inv.tools {
            *stock.entry(tool.clone()).or_default() += 1;
        }
        for (_, items) in self.state.chests.iter().filter(|c| near(job.site, c.0)) {
            for (item, n) in items {
                *stock.entry(item.clone()).or_default() += n;
            }
        }
        stock
    }

    pub fn site_chests(&self, job: &Job) -> Vec<BlockPos> {
        let here = self.state.chests.iter().filter(|c| near(job.site, c.0) && c.1.values().any(|n| *n > 0));
        here.map(|c| BlockPos::new(c.0 .0, c.0 .1, c.0 .2)).collect()
    }

    /// What is still missing at the site but lies in a chest far away, as (item, count).
    fn to_haul(&self, job: &Job) -> Vec<(String, u32)> {
        let here = self.on_site(job);
        let list = job.shopping().into_iter().filter_map(|(item, need)| {
            let missing = need.saturating_sub(here.get(&item).copied().unwrap_or(0));
            let far = self.stored_where(&item, &|c| !near(job.site, c));
            Some((item, missing.min(far))).filter(|l| l.1 > 0)
        });
        list.collect()
    }

    /// Bring everything to the site and stand on it.
    pub fn deliver(&mut self, job: &Job) -> Res<()> {
        let mut full = Vec::new();
        for _ in 0..TRIPS {
            self.upkeep()?;
            let mut loaded = 0;
            for (item, count) in self.to_haul(job) {
                let room = self.body.free_slots().saturating_sub(KEEP_FREE) as u32 * u32::from(max_stack(&item));
                if room > 0 {
                    let before = self.body.count(&item);
                    let site = job.site;
                    self.fetch_where(&item, count.min(room), &|c| !near(site, c))?;
                    loaded += self.body.count(&item).saturating_sub(before);
                }
            }
            if self.to_haul(job).is_empty() {
                return self.go_to_site(job.site);
            }
            // more is waiting than fits: unload beside the site
            if self.unload(job, &mut full)? == 0 && loaded == 0 {
                return soft("no inventory room to haul with: empty the bot's inventory and run again");
            }
        }
        soft("hauling takes too many trips")
    }

    /// Put the carried materials into a chest beside the site. Returns how many kinds went in.
    fn unload(&mut self, job: &Job, full: &mut Vec<Cell>) -> Res<usize> {
        let carried = self.body.carried();
        let items: Vec<(String, u32)> = job.shopping().keys()
            .filter_map(|i| carried.items.get(i).map(|&n| (i.clone(), n)))
            .collect();
        if items.is_empty() {
            return Ok(0);
        }
        let chest = self.supply_chest(job, full)?;
        let moved = self.put_into(chest, &items)?;
        if moved == 0 {
            full.push((chest.x, chest.y, chest.z));
            self.state.stations.remove("chest");
        }
        Ok(moved)
    }

    /// A chest beside the site with room: one placed earlier, or a new one.
    fn supply_chest(&mut self, job: &Job, full: &[Cell]) -> Res<BlockPos> {
        let known = self.state.chests.iter().map(|c| c.0).find(|&c| near(job.site, c) && !full.contains(&c));
        match known {
            Some(c) => {
                self.state.stations.insert("chest".into(), c);
            }
            None => {
                self.state.stations.retain(|name, &mut c| name != "chest" || (near(job.site, c) && !full.contains(&c)));
                if !self.state.stations.contains_key("chest") && self.body.count("chest") == 0 {
                    self.build_chest()?;
                }
            }
        }
        let (x, _, z) = depot(job);
        self.travel_to(x, z, 2)?;
        self.station("chest")
    }

    fn go_to_site(&mut self, site: Cell) -> Res<()> {
        self.travel_to(site.0, site.2, 3)?;
        let estimate = move |c: Cell| ((c.0 - site.0).abs() + (c.2 - site.2).abs()) as u32 * 10;
        self.go(&|_, c| c == site, &estimate)
    }
}
