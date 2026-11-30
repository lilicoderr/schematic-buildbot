//! The end-to-end body in the stronghold (eyes, throws, the portal room) and in the End (the
//! scripted fight of `Sim`).

use super::dragon_e2e::{FLOOR, ROOM, STRONGHOLD};
use super::dragon_e2e_body::E2e;
use crate::nav::Cell;
use crate::survival::act::error::{fail, Result};
use crate::survival::combat::grid::Grid;
use crate::survival::end::driver::{EndBody, Snap};
use crate::survival::end::EndAct;
use crate::survival::run::Fail;
use crate::survival::stronghold::body::StrongBody;
use crate::survival::stronghold::eyes::EYE;
use crate::world::{BlockPos, Face, Vec3};
use std::collections::HashMap;

#[derive(Default)]
pub struct StrongState {
    pub frames: HashMap<BlockPos, bool>,
    pub throws: u32,
    pub dug: u32,
}

fn ring() -> Vec<BlockPos> {
    let mut v = Vec::new();
    for dx in -2..=2i32 {
        for dz in -2..=2i32 {
            if dx.abs().max(dz.abs()) == 2 && dx.abs().min(dz.abs()) < 2 {
                v.push(BlockPos::new(ROOM.0 + dx, FLOOR, ROOM.1 + dz));
            }
        }
    }
    v
}

impl E2e {
    fn take(&mut self, item: &str, n: u32) -> Result<()> {
        match self.m.inv.items.get_mut(item) {
            Some(c) if *c >= n => *c -= n,
            _ => return fail(format!("not {n} x {item}")),
        }
        self.m.inv.items.retain(|_, c| *c > 0);
        Ok(())
    }
    fn give(&mut self, item: &str, n: u32) {
        *self.m.inv.items.entry(item.to_string()).or_insert(0) += n;
    }
}

impl StrongBody for E2e {
    fn cell(&self) -> Cell {
        self.m.feet
    }
    fn feet(&self) -> Vec3 {
        Vec3::new(f64::from(self.m.feet.0) + 0.5, f64::from(self.m.feet.1), f64::from(self.m.feet.2) + 0.5)
    }
    fn count(&self, item: &str) -> i32 {
        (self.m.inv.items.get(item).copied().unwrap_or(0)) as i32
    }
    fn walk(&mut self, route: &[Cell]) -> Result<()> {
        assert_eq!(route.first(), Some(&self.m.feet));
        for w in route.windows(2) {
            assert_eq!((w[0].0 - w[1].0).abs() + (w[0].2 - w[1].2).abs(), 1, "{route:?}");
            assert!((-3..=1).contains(&(w[1].1 - w[0].1)));
        }
        self.m.feet = route[route.len() - 1];
        Ok(())
    }
    fn dig(&mut self, at: BlockPos) -> Result<()> {
        let n = self.raw(at);
        assert!(crate::survival::stronghold::dig::never_dug(n).is_none(), "dug {n} at {at:?}");
        self.strong.dug += 1;
        self.m.changed.insert(at, "air");
        Ok(())
    }
    fn craft_eyes(&mut self, times: i32) -> Result<i32> {
        let t = times as u32;
        self.take("blaze_powder", t)?;
        self.take("ender_pearl", t)?;
        self.give(EYE, t);
        Ok(times)
    }
    fn craft_powder(&mut self, times: i32) -> Result<i32> {
        self.take("blaze_rod", times as u32)?;
        self.give("blaze_powder", 2 * times as u32);
        Ok(times)
    }
    fn throw_eye(&mut self) -> Result<Vec<Vec3>> {
        self.take(EYE, 1)?;
        self.strong.throws += 1;
        let me = StrongBody::feet(self);
        let (dx, dz) = (f64::from(STRONGHOLD.0) + 0.5 - me.x, f64::from(STRONGHOLD.1) + 0.5 - me.z);
        let dist = dx.hypot(dz);
        let (ux, uz) = (dx / dist, dz / dist);
        let over = dist < 6.0;
        let n = 14;
        Ok((0..n)
            .map(|i| {
                let t = f64::from(i);
                let go = if over { 0.2 * t } else { t.min(12.0) };
                let y = if over { me.y + 1.6 - 0.3 * t } else { me.y + 1.6 + 0.1 * t.min(8.0) };
                Vec3::new(me.x + ux * go, y, me.z + uz * go)
            })
            .collect())
    }
    fn collect_eyes(&mut self) -> Result<i32> {
        // one in five breaks
        if !self.strong.throws.is_multiple_of(5) {
            self.give(EYE, 1);
            return Ok(1);
        }
        Ok(0)
    }
    fn use_on(&mut self, item: &str, block: BlockPos, _face: Face, _aim: Vec3) -> Result<()> {
        assert_eq!(item, EYE);
        self.take(EYE, 1)?;
        self.strong.frames.insert(block, true);
        if ring().iter().all(|p| self.strong.frames.get(p) == Some(&true)) {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    self.m.changed.insert(BlockPos::new(ROOM.0 + dx, FLOOR, ROOM.1 + dz), "end_portal");
                }
            }
        }
        Ok(())
    }
    fn find(&self, names: &[&str], limit: usize) -> Vec<BlockPos> {
        let mut v: Vec<BlockPos> = self.m.changed.iter().filter(|e| names.contains(e.1)).map(|e| *e.0).collect();
        if names.contains(&"end_portal_frame") {
            v.extend(ring());
        }
        v.truncate(limit);
        v
    }
    fn frame_eye(&self, at: BlockPos) -> Option<bool> {
        ring().contains(&at).then(|| self.strong.frames.get(&at).copied().unwrap_or(false))
    }
    fn open_door(&mut self, _at: BlockPos) -> Result<()> {
        Ok(())
    }
    fn shelter(&mut self, _ticks: u32) -> Result<()> {
        Ok(())
    }
    fn day_time(&self) -> Option<i64> {
        Some(1000)
    }
    fn pass(&mut self, _ticks: u32) -> Result<()> {
        Ok(())
    }
    fn travel(&mut self, goal: Cell, _within: i32) -> Result<()> {
        self.m.feet = goal;
        Ok(())
    }
}

impl EndBody for E2e {
    fn grid(&self) -> Box<dyn Grid + '_> {
        EndBody::grid(&self.sim)
    }
    fn snap(&self) -> Snap {
        let mut s = EndBody::snap(&self.sim);
        s.beds = self.m.inv.items.iter().filter(|e| e.0.ends_with("_bed")).map(|e| *e.1 as i32).sum();
        s
    }
    fn act(&mut self, a: &EndAct) -> std::result::Result<(), Fail> {
        EndBody::act(&mut self.sim, a)
    }
    fn tick(&mut self) -> std::result::Result<(), Fail> {
        let r = EndBody::tick(&mut self.sim);
        if self.die_in_end > 0 && self.sim.tick >= 300 {
            self.die_in_end -= 1;
            self.sim.health = 0.0;
        }
        r
    }
}
