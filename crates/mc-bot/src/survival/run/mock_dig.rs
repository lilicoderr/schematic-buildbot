//! The mock's digging rules.

use super::body::{soft, Body, Fail, Res};
use super::ground::liquid;
use super::mock::{drop_of, Mock};
use super::safety::SIDES;
use crate::survival::plan::data::Data;
use crate::survival::plan::tools::can_harvest;
use crate::world::BlockPos;

impl Mock {
    pub(super) fn dig_rules(&mut self, p: BlockPos) -> Res<()> {
        let name = self.get(p);
        assert!(!(p.x == self.feet.0 && p.z == self.feet.2 && p.y < self.feet.1), "dug straight down");
        assert!(SIDES.iter().all(|&s| !liquid(self.get(p.offset(s)))), "dug next to a liquid at {p:?}");
        if !self.can_reach(p) {
            return soft(format!("{name} at {p:?} is not in sight from {:?}", self.feet));
        }
        self.dug += 1;
        if self.mob_at_dig == Some(self.dug) {
            self.hostiles = 1;
        }
        if self.die_at_dig == Some(self.dug) {
            self.deaths += 1;
            return Err(Fail::Died);
        }
        if self.lose_at_dig == Some(self.dug) {
            return Err(Fail::Lost("connection lost".into()));
        }
        let facts = &Data::get().blocks[name];
        let harvest = can_harvest(name, facts, None) || self.inv.tools.iter().any(|t| can_harvest(name, facts, Some(&t.0)));
        if facts.hardness > 0.0 {
            let best = self.inv.tools.iter_mut().find(|t| can_harvest(name, facts, Some(&t.0)) && name.ends_with("_ore"));
            if let Some(t) = best {
                t.1 -= 1;
            }
            self.inv.tools.retain(|t| t.1 > 0);
        }
        self.changed.insert(p, "air");
        if let Some(d) = drop_of(name).filter(|_| harvest) {
            let key = Data::get().blocks.get_key_value(d).map(|b| &**b.0);
            let item: &'static str = match d {
                "raw_iron" => "raw_iron",
                "coal" => "coal",
                "flint" => "flint",
                "diamond" => "diamond",
                _ => key.unwrap_or("dirt"),
            };
            self.drops.push((p, item));
        }
        Ok(())
    }
}
