//! The mock as a [`Body`].

use super::body::{soft, Animal, Body, CraftJob, Res, SmeltJob};
use super::early_order::WOOL;
use super::ground::{carries, passable};
use super::mock::{animal_drops as mock_animal_drops, Mock};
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
        self.looks.set(self.looks.get() + 1);
        super::mock::LOOKS.with(|l| l.set(l.get() + 1));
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
        self.hunger
    }
    fn step(&mut self, to: Cell) -> Res<()> {
        let (dx, dy, dz) = (to.0 - self.feet.0, to.1 - self.feet.1, to.2 - self.feet.2);
        assert!(dx.abs() + dz.abs() == 1 && (-6..=1).contains(&dy), "illegal step {:?} -> {to:?}", self.feet);
        if !self.standable(to) {
            return soft(format!("cannot stand at {to:?}"));
        }
        if self.refuse_steps.contains(&to) {
            return soft(format!("the step to {to:?} did not arrive (test refusal)"));
        }
        // a step down: the body still stands at the higher level while it crosses into the lower
        // cell, so the two cells above that cell at the higher level must be clear
        if dy == -1 && !(passable(self.get(BlockPos::new(to.0, self.feet.1, to.2))) && passable(self.get(BlockPos::new(to.0, self.feet.1 + 1, to.2)))) {
            return soft(format!("the body does not fit onto {to:?} from {:?}", self.feet));
        }
        self.feet = to;
        self.breathe(if self.get(at(to)) == "water" { 10 } else { 4 });
        self.spider_tick();
        Ok(())
    }
    fn air(&self) -> Option<i32> {
        Some(self.air)
    }
    fn boat_across(&mut self, x: i32, z: i32) -> Res<Cell> {
        // as the live launch: water must be in reach of the standing cell
        if !super::water_run::can_launch(&*self, self.feet) {
            return soft("no water within reach to launch from");
        }
        let planks = self
            .inv
            .items
            .iter()
            .find(|(k, n)| k.ends_with("_planks") && **n >= 5)
            .map(|(k, _)| k.clone());
        let Some(planks) = planks else {
            return soft("no planks for a boat");
        };
        // the boat floats on the surface: the water is one block below the feet on the bank
        let (fx, fy, fz) = self.feet;
        let level = fy - 1;
        let n = (x - fx).abs().max((z - fz).abs()).max(1);
        // the boat is put on the first water within reach (2 blocks), then rows on through water
        let mut last = self.feet;
        let mut afloat = false;
        for k in 1..=n {
            let c = (fx + (x - fx) * k / n, level, fz + (z - fz) * k / n);
            if self.get(at(c)) != "water" {
                if afloat || k > 2 {
                    break;
                }
                continue;
            }
            afloat = true;
            last = c;
        }
        if last == self.feet {
            return soft("no water to row on");
        }
        self.take(&planks, 5)?;
        self.rowed += 1;
        self.feet = last;
        self.air = 300;
        Ok(last)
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
        self.breathe(8);
        Ok(())
    }
    fn dig(&mut self, p: BlockPos) -> Res<()> {
        // as the live dig: there is nothing to break in open air or fluid
        if matches!(self.get(p), "air" | "cave_air" | "water" | "lava") {
            return soft(format!("nothing to dig at {p:?} ({})", self.get(p)));
        }
        if let Some(age) = self.crop_age(p) {
            if !self.can_reach(p) {
                return soft("the crop is not in reach");
            }
            let ripe = age >= 7;
            let gives: &[&'static str] = match (self.get(p), ripe) {
                ("wheat", true) => &["wheat", "wheat_seeds"],
                ("wheat", false) => &["wheat_seeds"],
                ("carrots", true) => &["carrot", "carrot"],
                ("potatoes", true) => &["potato", "potato"],
                ("carrots", false) => &["carrot"],
                ("potatoes", false) => &["potato"],
                _ => &[],
            };
            self.drops.extend(gives.iter().map(|d| (p, *d)));
            self.changed.insert(p, "air");
            self.ages.remove(&p);
            return Ok(());
        }
        // a bed is two cells: breaking one takes the other with it, and drops one bed
        if self.get(p).ends_with("_bed") {
            for d in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let q = BlockPos::new(p.x + d.0, p.y, p.z + d.1);
                if self.get(q).ends_with("_bed") {
                    self.changed.insert(q, "air");
                }
            }
        }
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
        self.breathe(10);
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
        if self.silent_craft {
            return Ok(());
        }
        for item in job.rows.iter().flatten().filter(|i| !i.is_empty()) {
            self.take(item, job.times)?;
        }
        // the yield of one craft: four planks, sticks and arrows, one of the rest
        let per = if job.output.ends_with("_planks") || job.output == "stick" || job.output == "arrow" { 4 } else { 1 };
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
        if self.meals == 0 {
            return soft("no food");
        }
        self.meals -= 1;
        self.hunger = (self.hunger + 6).min(20);
        Ok(())
    }
    fn blazes(&self) -> Vec<super::body::BlazeSeen> {
        self.blazes.iter().map(|b| super::body::BlazeSeen { id: b.0, distance: 2.5, sees_me: true, volley: false, eye_dist: 2.0, dy: 0.0, health: 20.0, line: true, incoming: false, at: (0, 0) }).collect()
    }
    fn placed_cells(&self) -> Vec<BlockPos> {
        self.changed.iter().filter(|(_, n)| **n != "air").map(|(p, _)| *p).collect()
    }
    fn place_at(&mut self, item: &str, p: BlockPos) -> Res<()> {
        self.put_sighted(item, p)
    }
    fn place_jump_at(&mut self, item: &str, p: BlockPos) -> Res<()> {
        self.put_jump_sighted(item, p)
    }
    fn camp_move(&mut self, m: super::body::CampMove) -> Res<()> {
        self.camp_log.push(m);
        if let super::body::CampMove::Strike(id) = m {
            if let Some(b) = self.blazes.iter_mut().find(|b| b.0 == id) {
                b.1 -= 6.0;
            }
            if self.blazes.iter().any(|b| b.1 <= 0.0) {
                self.blazes.retain(|b| b.1 > 0.0);
                *self.inv.items.entry("blaze_rod".into()).or_insert(0) += 1;
            }
        }
        Ok(())
    }
    fn health(&self) -> f32 {
        self.health
    }
    fn hostiles_near(&self, at: Cell, radius: f64) -> u32 {
        let near = self.spiders.iter().filter(|(_, s)| f64::from(s.0 - at.0).hypot(f64::from(s.2 - at.2)) <= radius).count() as u32;
        self.hostiles + near
    }
    fn foes(&self) -> Vec<super::body::Foe> {
        self.foes.clone()
    }
    fn worn_armor(&self) -> Vec<&'static str> {
        self.worn.clone()
    }
    fn armor_points(&self) -> u32 {
        self.armor
    }
    fn has_shield(&self) -> bool {
        self.inv.items.contains_key("shield") || self.worn.contains(&"shield")
    }
    fn has_bow(&self) -> bool {
        self.inv.items.contains_key("bow")
    }
    fn threat(&self) -> super::arbiter::Threat {
        self.threat
    }
    fn creepers(&self) -> Vec<Cell> {
        self.creepers.clone()
    }
    fn wall_off(&mut self, toward: Cell) -> Res<()> {
        let item = super::ctx::SCAFFOLD.iter().copied().find(|s| self.inv.items.get(*s).is_some_and(|n| *n > 0));
        let Some(item) = item else { return soft("no block") };
        self.hostiles = 0;
        let cells = super::care::wall_cells(self.feet, toward);
        let free: Vec<_> = cells.into_iter().filter(|p| passable(self.get(*p))).collect();
        // as the live wall: a cell that cannot be seen is skipped, and only "none placed" is a failure
        let open = free.len();
        let mut placed = 0;
        let mut why = String::from("no wall cell to fill");
        for p in free {
            match self.put_sighted(item, p) {
                Ok(()) => placed += 1,
                Err(e) => why = format!("{e}"),
            }
        }
        if open > 0 && placed == 0 {
            return soft(format!("no block could be placed: {why}"));
        }
        Ok(())
    }
    fn respawn(&mut self) -> Res<()> {
        let died = self.feet;
        self.feet = (0, 64, 0);
        // everything carried drops at the place of death
        if let Some(o) = self.spill {
            let at = BlockPos::new(died.0 + o.0, died.1 + o.1, died.2 + o.2);
            let items: Vec<String> = self.inv.items.iter().flat_map(|(k, n)| std::iter::repeat_n(k.clone(), *n as usize)).collect();
            self.drops.extend(items.into_iter().map(|k| (at, &*Box::leak(k.into_boxed_str()))));
        }
        self.inv = Inventory::default();
        self.health = 20.0;
        // the respawn is always in the Overworld
        if self.dim.is_some() {
            self.dim = Some(crate::survival::nether::dimension::Dim::Overworld);
        }
        Ok(())
    }
    fn animals(&self, radius: f64) -> Vec<Animal> {
        let here = cell_feet(self.feet);
        let mut found: Vec<(f64, Animal)> = self.animals.iter()
            .map(|a| (here.dist(cell_feet(a.at)), Animal { id: a.id, species: a.species, at: a.at, baby: a.baby, named: a.named, white: a.white, wool: a.wool }))
            .filter(|f| f.0 <= radius)
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        found.into_iter().map(|f| f.1).collect()
    }
    fn attack(&mut self, id: i32) -> Res<()> {
        let here = cell_feet(self.feet);
        let Some(i) = self.animals.iter().position(|a| a.id == id) else { return soft("no such animal") };
        let a = self.animals[i].clone();
        assert!(!a.named && !mock_animal_drops(a.species).is_empty(), "attacked what must be left alone: {a:?}");
        if here.horiz_dist(cell_feet(a.at)) > 3.2 || (a.at.1 - self.feet.1).abs() > 2 {
            return soft("the animal is out of reach");
        }
        self.swings += 1;
        let sword = self.inv.tools.iter().any(|t| t.0.ends_with("_sword"));
        self.animals[i].hp -= if sword { 6 } else { 2 };
        if self.animals[i].hp <= 0 {
            self.animals.remove(i);
            let p = BlockPos::new(a.at.0, a.at.1, a.at.2);
            self.drops.extend(mock_animal_drops(a.species).iter().map(|d| (p, *d)));
            // a sheep leaves wool of its own colour, unless it was sheared
            if a.species == "sheep" && a.wool & 0x10 == 0 {
                self.drops.push((p, WOOL[usize::from(a.wool & 0x0f)]));
            }
        }
        Ok(())
    }
    fn feed(&mut self, id: i32, item: &str) -> Res<()> {
        if !self.animals.iter().any(|a| a.id == id) {
            return soft("no such animal");
        }
        self.take(item, 1)?;
        self.fed.push(id);
        Ok(())
    }
    fn use_on(&mut self, item: &str, p: BlockPos) -> Res<()> {
        let above = BlockPos::new(p.x, p.y + 1, p.z);
        if !self.can_reach(p) {
            return soft("not in reach");
        }
        match item {
            h if h.ends_with("_hoe") => {
                if !self.inv.tools.iter().any(|t| t.0 == h) || !matches!(self.get(p), "dirt" | "grass_block") || self.get(above) != "air" {
                    return soft("cannot till here");
                }
                self.changed.insert(p, "farmland");
            }
            "wheat_seeds" | "carrot" | "potato" | "beetroot_seeds" => {
                if self.get(p) != "farmland" || self.get(above) != "air" {
                    return soft("no farmland there");
                }
                self.take(item, 1)?;
                let crop = match item { "wheat_seeds" => "wheat", "carrot" => "carrots", "potato" => "potatoes", _ => "beetroots" };
                self.changed.insert(above, crop);
                self.ages.insert(above, 0);
            }
            "bone_meal" => {
                self.take(item, 1)?;
                if let Some(a) = self.ages.get_mut(&p) {
                    *a = (*a + 3).min(7);
                }
            }
            other => return soft(format!("mock: nothing to do with {other}")),
        }
        Ok(())
    }
    fn place_bed(&mut self, item: &str, foot: BlockPos, toward: (i32, i32)) -> Res<()> {
        let head = BlockPos::new(foot.x + toward.0, foot.y, foot.z + toward.1);
        if !passable(self.get(foot)) || !passable(self.get(head)) || !carries(self.get(foot.below())) || !carries(self.get(head.below())) {
            return soft("no two free cells on the floor for a bed");
        }
        self.put(item, foot)?;
        let name = self.get(foot);
        self.changed.insert(head, name);
        self.beds_placed += 1;
        Ok(())
    }
    fn sleep_in_bed(&mut self, at: BlockPos) -> Res<()> {
        if !self.get(at).ends_with("_bed") {
            return soft("no bed there");
        }
        // the server lets one sleep only in the night (12542..23459) and not with monsters near
        let night = self.time.is_some_and(|t| (12_542..23_459).contains(&t.rem_euclid(24_000)));
        if night && !self.refuse_sleep && self.dim == Some(crate::survival::nether::dimension::Dim::Overworld) {
            self.slept += 1;
            // the night is skipped: morning comes at once
            self.time = Some(0);
        }
        Ok(())
    }
    fn wake_up(&mut self) -> Res<()> {
        self.woke += 1;
        self.woke_at = self.time;
        Ok(())
    }
    fn crop_age(&self, p: BlockPos) -> Option<u8> {
        matches!(self.get(p), "wheat" | "carrots" | "potatoes" | "beetroots").then(|| self.ages.get(&p).copied().unwrap_or(0))
    }
    fn dimension(&self) -> Option<crate::survival::nether::dimension::Dim> {
        self.dim
    }
    fn day_time(&self) -> Option<i64> {
        self.time
    }
    fn is_night(&self) -> bool {
        self.time.is_some_and(crate::survival::act::wear::night)
    }
    fn rest(&mut self, millis: u64) -> Res<()> {
        if std::mem::take(&mut self.mob_in_bed) {
            self.hostiles = 1;
            self.health -= 2.0;
        }
        if let Some(t) = self.time.as_mut() {
            *t += (millis / 50) as i64;
        }
        self.spider_tick();
        if self.hunger >= 18 {
            self.health = (self.health + 1.0).min(20.0);
        }
        Ok(())
    }
}
