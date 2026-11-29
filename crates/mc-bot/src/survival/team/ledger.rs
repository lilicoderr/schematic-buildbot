//! The shared resource ledger: what the team needs, what is in the chest depot, who carries what.
//! Items change hands only through the depot (drop, then pick up), and every move is checked.

use super::{BotId, Pos};
use std::collections::BTreeMap;

type Items = BTreeMap<String, i64>;

#[derive(Debug, Default)]
pub struct Ledger {
    pub depot: Option<Pos>,
    stock: Items,
    needs: Items,
    carried: BTreeMap<BotId, Items>,
}

/// Items a miner fetches (the rest is for gatherers).
pub fn is_mined(item: &str) -> bool {
    ["stone", "cobble", "deepslate", "_ore", "raw_", "coal", "diamond", "andesite", "diorite", "granite", "gravel", "obsidian"].iter().any(|k| item.contains(k))
}

fn add(m: &mut Items, item: &str, n: i64) {
    let e = m.entry(item.to_string()).or_insert(0);
    *e += n;
    if *e == 0 {
        m.remove(item);
    }
}

impl Ledger {
    pub fn new(depot: Option<Pos>) -> Self {
        Ledger { depot, ..Default::default() }
    }

    /// Set the amount the team wants to have (in the depot or on its way there).
    pub fn set_need(&mut self, item: &str, n: i64) {
        if n <= 0 {
            self.needs.remove(item);
        } else {
            self.needs.insert(item.to_string(), n);
        }
    }

    pub fn stock(&self, item: &str) -> i64 {
        self.stock.get(item).copied().unwrap_or(0)
    }

    pub fn carried_by(&self, bot: BotId, item: &str) -> i64 {
        self.carried.get(&bot).and_then(|m| m.get(item)).copied().unwrap_or(0)
    }

    pub fn carried_total(&self, item: &str) -> i64 {
        self.carried.values().filter_map(|m| m.get(item)).sum()
    }

    /// A bot picked something up in the world.
    pub fn gain(&mut self, bot: BotId, item: &str, n: i64) {
        if n > 0 {
            add(self.carried.entry(bot).or_default(), item, n);
        }
    }

    /// Drop into the depot chest. All or nothing.
    pub fn deposit(&mut self, bot: BotId, item: &str, n: i64) -> Result<(), String> {
        if n <= 0 || self.carried_by(bot, item) < n {
            return Err(format!("bot {bot} does not carry {n} {item}"));
        }
        add(self.carried.entry(bot).or_default(), item, -n);
        add(&mut self.stock, item, n);
        Ok(())
    }

    /// Take out of the depot chest. All or nothing.
    pub fn withdraw(&mut self, bot: BotId, item: &str, n: i64) -> Result<(), String> {
        if n <= 0 || self.stock(item) < n {
            return Err(format!("depot has {} {item}, not {n}", self.stock(item)));
        }
        add(&mut self.stock, item, -n);
        add(self.carried.entry(bot).or_default(), item, n);
        Ok(())
    }

    /// The builders used material up (it left the team's hands for good).
    pub fn consume(&mut self, bot: BotId, item: &str, n: i64) -> Result<(), String> {
        if n <= 0 || self.carried_by(bot, item) < n {
            return Err(format!("bot {bot} does not carry {n} {item}"));
        }
        add(self.carried.entry(bot).or_default(), item, -n);
        if let Some(v) = self.needs.get_mut(item) {
            *v -= n;
            if *v <= 0 {
                self.needs.remove(item);
            }
        }
        Ok(())
    }

    /// Items the team still has to gather: need - depot - carried, only the positive ones.
    pub fn deficits(&self) -> Vec<(String, i64)> {
        self.needs
            .iter()
            .filter_map(|(k, n)| {
                let d = n - self.stock(k) - self.carried_total(k);
                (d > 0).then(|| (k.clone(), d))
            })
            .collect()
    }

    pub fn total_deficit(&self) -> i64 {
        self.deficits().iter().map(|(_, d)| d).sum()
    }

    /// The part of the deficit that comes out of the ground (stone, ores, coal).
    pub fn mining_deficit(&self) -> i64 {
        self.deficits().iter().filter(|(k, _)| is_mined(k)).map(|(_, d)| d).sum()
    }

    /// Items in the depot that some builder still needs (a hauler should bring them).
    pub fn ready_to_haul(&self) -> i64 {
        self.needs.keys().map(|k| self.stock(k).min(self.needs[k])).sum()
    }
}
