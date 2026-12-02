//! [`Body`] on the real action layer.

use super::body::{soft, Animal, Body, CraftJob, Fail, Res, SmeltJob};
use super::protect::PLAYER_LEAVES;
use crate::nav::Cell;
use crate::survival::act::{self, smelt::Smelt, Hands};
use crate::survival::plan::{tools::tool_of, Inventory};
use crate::world::BlockPos;
use std::io;
use std::time::Duration;

/// Sort a failed action into: dead, gone, or worth another try.
pub(super) fn sorted<T>(h: &Hands, result: io::Result<T>) -> Res<T> {
    let died = crate::tr!("died", "사망");
    if h.client.is_dead() || h.client.kicked.as_deref() == Some(died.as_str()) {
        return Err(Fail::Died);
    }
    result.map_err(|e| match &h.client.kicked {
        Some(why) => Fail::Lost(format!("disconnected: {why}")),
        // the action layer's own reasons; anything else is the connection failing
        None if e.kind() == io::ErrorKind::Other => Fail::Soft(e.to_string()),
        None => Fail::Lost(e.to_string()),
    })
}

impl Body for Hands {
    fn strong(&mut self) -> Option<&mut dyn crate::survival::stronghold::body::StrongBody> {
        Some(self)
    }
    fn nether(&mut self) -> Option<&mut dyn crate::survival::nether::body::NetherBody> {
        Some(self)
    }
    fn feet(&self) -> Cell {
        self.cell()
    }
    fn corrections(&self) -> u32 {
        self.client.teleports
    }
    fn dump_stall(&self, note: &str, before: Cell, look_for: &[&str]) {
        use std::fmt::Write as _;
        let Ok(dir) = std::env::var("MCBOT_STALL_DIR") else { return };
        let now = self.cell();
        // the nearest block of `look_for` in the cube (the wanted ore, log, stone ...)
        let mut target: Option<Cell> = None;
        let mut best = i32::MAX;
        for dy in -3..=3 {
            for dz in -3..=3 {
                for dx in -3..=3 {
                    let p = (now.0 + dx, now.1 + dy, now.2 + dz);
                    let name = self.block(BlockPos::new(p.0, p.1, p.2));
                    let d = dx.abs() + dy.abs() + dz.abs();
                    if name.is_some_and(|n| look_for.contains(&n)) && d < best {
                        best = d;
                        target = Some(p);
                    }
                }
            }
        }
        let mut out = String::new();
        let _ = writeln!(out, "note: {note}");
        let _ = writeln!(out, "before (last progress) cell: {before:?}");
        let _ = writeln!(out, "now cell: {now:?}, feet {:?}, server corrections so far: {}", self.client.feet, self.client.teleports);
        let target_name = target.and_then(|p| self.block(BlockPos::new(p.0, p.1, p.2))).unwrap_or("none");
        let _ = writeln!(out, "nearest wanted block: {target:?} ({target_name})");
        for (label, c) in [("around the bot", Some(now)), ("around the target", target)] {
            let Some(c) = c else { continue };
            let _ = writeln!(out, "== 7x7x7 {label} {c:?} (rows z, columns x from -3 to +3, top y first)");
            for dy in (-3..=3).rev() {
                let _ = writeln!(out, "y={}:", c.1 + dy);
                for dz in -3..=3 {
                    let row: Vec<&str> = (-3..=3)
                        .map(|dx| self.block(BlockPos::new(c.0 + dx, c.1 + dy, c.2 + dz)).unwrap_or("?"))
                        .collect();
                    let _ = writeln!(out, "  z={:<4} {}", c.2 + dz, row.join(" "));
                }
            }
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(std::path::Path::new(&dir).join(format!("stall-{stamp}.txt")), out);
    }
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        let name = self.block_name(p)?;
        if name.ends_with("_leaves") {
            let state = self.client.chunks.state(p).and_then(crate::state_ids::state_of);
            if state.is_none_or(|(_, props)| props.get("persistent").is_none_or(|v| v != "false")) {
                return Some(PLAYER_LEAVES);
            }
        }
        Some(name)
    }
    fn carried(&self) -> Inventory {
        let mut out = Inventory::default();
        for stack in self.inv.player.slots[9..45].iter().flatten() {
            let name = self.item_name(stack.item);
            let uses = tool_of(name).and_then(|_| act::tables::max_damage(name));
            let uses = uses.map(|max| u32::from(max).saturating_sub(stack.damage.max(0) as u32));
            out.add(name, stack.count.max(0) as u32, uses);
        }
        out
    }
    fn free_slots(&self) -> usize {
        self.inv.free_storage_slots()
    }
    fn food(&self) -> i32 {
        self.vitals.food
    }
    fn step(&mut self, to: Cell) -> Res<()> {
        let r = self.step_to(to);
        sorted(self, r)
    }
    fn boat_across(&mut self, x: i32, z: i32) -> Res<Cell> {
        let r = self.row_across(x, z);
        sorted(self, r).map(|()| self.cell())
    }
    fn swim_up(&mut self) -> Res<()> {
        let r = self.swim_step();
        sorted(self, r)
    }
    fn dig(&mut self, p: BlockPos) -> Res<()> {
        let r = self.dig_block(p);
        sorted(self, r).map(drop)
    }
    fn can_reach(&self, p: BlockPos) -> bool {
        self.sight_from(self.client.feet, p).is_some()
    }
    fn bridge(&mut self, item: &str, floor: BlockPos) -> Res<()> {
        let r = self.bridge_with(item, floor);
        sorted(self, r)
    }
    fn pillar(&mut self, item: &str) -> Res<()> {
        let r = self.pillar_with(item);
        sorted(self, r)
    }
    fn placed_cells(&self) -> Vec<BlockPos> {
        self.placed.iter().copied().collect()
    }
    fn place_nearby(&mut self, item: &str) -> Res<BlockPos> {
        let r = Hands::place_nearby(self, item);
        sorted(self, r)
    }
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()> {
        let ids: Vec<i32> = items.iter().filter_map(|i| self.client.ver.tables.item_id(i)).collect();
        // without a drop of the wanted kind in range there is nothing to wait for
        let r = self.idle(Duration::from_millis(100)).and_then(|()| {
            if self.drops.near(self.client.feet, radius, &ids).is_empty() {
                return Ok(0);
            }
            Hands::collect(self, &ids, radius, Duration::from_secs(12))
        });
        sorted(self, r).map(drop)
    }
    fn craft(&mut self, job: &CraftJob, table: Option<BlockPos>) -> Res<()> {
        let rows: Vec<Vec<&str>> = job.rows.iter().map(|r| r.iter().map(String::as_str).collect()).collect();
        let pattern: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
        let times = job.times as i32;
        let r = match table {
            Some(at) => self.craft_table(at, &pattern, &job.output, times),
            None => self.craft_inventory(&pattern, &job.output, times),
        };
        sorted(self, r).map(drop)
    }
    fn smelt(&mut self, furnace: BlockPos, job: &SmeltJob) -> Res<()> {
        let job = Smelt {
            input: &job.input,
            count: job.count as i32,
            fuel: &job.fuel,
            fuel_count: job.fuel_count as i32,
            output: &job.output,
        };
        let r = Hands::smelt(self, furnace, job);
        sorted(self, r).map(drop)
    }
    fn deposit(&mut self, chest: BlockPos, items: &[(String, u32)]) -> Res<Vec<(String, u32)>> {
        let r = self.chest_put(chest, items);
        sorted(self, r)
    }
    fn withdraw(&mut self, chest: BlockPos, item: &str, count: u32) -> Res<u32> {
        let r = self.chest_take(chest, item, count);
        sorted(self, r)
    }
    fn eat(&mut self) -> Res<()> {
        if self.food_available().is_none() {
            return soft("no food");
        }
        let r = Hands::eat(self);
        sorted(self, r).map(drop)
    }
    fn is_night(&self) -> bool {
        Hands::is_night(self)
    }
    fn day_time(&self) -> Option<i64> {
        self.day_time
    }
    fn health(&self) -> f32 {
        self.vitals.health
    }
    fn air(&self) -> Option<i32> {
        self.air
    }
    fn wear_best(&mut self) -> Res<()> {
        let r = Hands::wear_best(self);
        sorted(self, r).map(drop)
    }
    fn toss(&mut self, item: &str, count: u32) -> Res<u32> {
        let r = Hands::toss(self, item, count);
        sorted(self, r)
    }
    fn animals(&self, radius: f64) -> Vec<Animal> {
        self.animals_near(radius)
            .into_iter()
            .map(|(id, a)| Animal {
                id,
                species: a.species,
                at: crate::nav::feet_cell(a.pos),
                baby: a.baby,
                named: a.named,
                white: a.species != "sheep" || a.wool == 0,
                wool: if a.species == "sheep" { a.wool } else { 0 },
            })
            .collect()
    }
    fn attack(&mut self, id: i32) -> Res<()> {
        let r = self.strike_animal(id);
        sorted(self, r)
    }
    fn feed(&mut self, id: i32, item: &str) -> Res<()> {
        let r = self.feed_animal(id, item);
        sorted(self, r)
    }
    fn use_on(&mut self, item: &str, p: BlockPos) -> Res<()> {
        let r = self.use_on_top(item, p);
        sorted(self, r)
    }
    fn crop_age(&self, p: BlockPos) -> Option<u8> {
        self.age_at(p)
    }
    fn respawn(&mut self) -> Res<()> {
        self.come_back().map_err(|e| Fail::Lost(format!("could not respawn: {e}")))
    }
    fn place_bed(&mut self, item: &str, foot: BlockPos, toward: (i32, i32)) -> Res<()> {
        let r = Hands::place_bed(self, item, foot, toward);
        sorted(self, r)
    }
    fn sleep_in_bed(&mut self, at: BlockPos) -> Res<()> {
        let r = self.click_bed_to_sleep(at);
        sorted(self, r)
    }
    fn wake_up(&mut self) -> Res<()> {
        let r = self.leave_bed();
        sorted(self, r)
    }
    fn rest(&mut self, millis: u64) -> Res<()> {
        // the wait is game time: scaled to this run's tick rate (see `crate::tick`)
        let r = self.idle(crate::tick::game_wait(Duration::from_millis(millis)));
        sorted(self, r)
    }
}
