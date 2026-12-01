//! Mob drops as sources: which animals and monsters give an item, how many per kill and what a
//! kill costs. Passive animals are cheap; monsters are dear, and the runner only goes after them
//! when it was told it may (see `Run::hunt_hostile`).

use std::collections::BTreeMap;

/// Relative cost of one kill (a log is about 1.0): finding the animal, walking and fighting.
const PASSIVE_EFFORT: f32 = 3.0;
const HOSTILE_EFFORT: f32 = 14.0;
/// Seconds one kill takes, including the walk and picking up.
pub const PASSIVE_SECS: u32 = 25;
pub const HOSTILE_SECS: u32 = 45;

#[derive(Debug, Clone, Copy)]
pub struct Prey {
    pub mob: &'static str,
    pub hostile: bool,
    /// `(item, expected items per kill)` with looting 0.
    pub drops: &'static [(&'static str, f32)],
}

pub const PREY: &[Prey] = &[
    Prey { mob: "cow", hostile: false, drops: &[("beef", 2.0), ("leather", 1.0)] },
    Prey { mob: "pig", hostile: false, drops: &[("porkchop", 2.0)] },
    Prey { mob: "chicken", hostile: false, drops: &[("chicken", 1.0), ("feather", 1.0)] },
    Prey { mob: "sheep", hostile: false, drops: &[("mutton", 1.5), ("white_wool", 1.0)] },
    Prey { mob: "rabbit", hostile: false, drops: &[("rabbit", 0.5), ("rabbit_hide", 0.5)] },
    Prey { mob: "spider", hostile: true, drops: &[("string", 1.0), ("spider_eye", 0.33)] },
    Prey { mob: "skeleton", hostile: true, drops: &[("bone", 1.0), ("arrow", 1.0)] },
    Prey { mob: "zombie", hostile: true, drops: &[("rotten_flesh", 1.0)] },
    Prey { mob: "creeper", hostile: true, drops: &[("gunpowder", 1.0)] },
];

#[derive(Debug, Clone, PartialEq)]
pub struct HuntSource {
    /// Mobs that give the item, the cheapest first.
    pub mobs: Vec<&'static str>,
    pub per_kill: f32,
    pub hostile: bool,
    /// Relative cost of one item.
    pub cost: f32,
}

impl HuntSource {
    pub fn kills_for(&self, count: u32) -> u32 {
        (f64::from(count) / f64::from(self.per_kill) - 1e-4).ceil().max(1.0) as u32
    }

    pub fn secs_per_kill(&self) -> u32 {
        if self.hostile { HOSTILE_SECS } else { PASSIVE_SECS }
    }
}

fn effort(p: &Prey) -> f32 {
    if p.hostile { HOSTILE_EFFORT } else { PASSIVE_EFFORT }
}

/// Item -> its best hunt source: passive animals before monsters when both give it.
pub fn hunt_sources() -> BTreeMap<&'static str, HuntSource> {
    let mut found: BTreeMap<&'static str, Vec<(f32, &Prey, f32)>> = BTreeMap::new();
    for p in PREY {
        for &(item, per_kill) in p.drops {
            found.entry(item).or_default().push((effort(p) / per_kill, p, per_kill));
        }
    }
    found
        .into_iter()
        .map(|(item, mut all)| {
            all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.mob.cmp(b.1.mob)));
            let (cost, best, per_kill) = all[0];
            let mobs = all.iter().filter(|a| a.1.hostile == best.hostile).map(|a| a.1.mob).collect();
            (item, HuntSource { mobs, per_kill, hostile: best.hostile, cost })
        })
        .collect()
}

/// The pooled meat want: any cooked meat satisfies it, and raw meat held is cooked toward it.
pub const MEAT: &str = "meat";
/// The cooked meats a [`MEAT`] want is met with.
pub const MEATS: [&str; 5] = ["cooked_beef", "cooked_porkchop", "cooked_mutton", "cooked_chicken", "cooked_rabbit"];
/// The raw meat each of [`MEATS`] smelts from, in the same order.
pub const RAW_MEATS: [&str; 5] = ["beef", "porkchop", "mutton", "chicken", "rabbit"];
/// The passive animals that give meat: a pooled meat hunt takes whichever is in sight.
pub const MEAT_SPECIES: [&str; 5] = ["cow", "pig", "sheep", "chicken", "rabbit"];

/// Whether `item` is raw meat (what a passive animal drops before it is cooked).
pub fn is_raw_meat(item: &str) -> bool {
    RAW_MEATS.contains(&item)
}

/// The species the bot hunts for food or drops without being asked to: the passive ones.
pub fn passive_species() -> impl Iterator<Item = &'static str> {
    PREY.iter().filter(|p| !p.hostile).map(|p| p.mob)
}

impl super::solve::Solver {
    /// A hunt task for `count` x `item`; kills need no tools, so nothing else is acquired.
    pub fn hunt(&mut self, item: &str, source: &HuntSource, count: u32) {
        let kills = source.kills_for(count);
        // a pooled meat want takes any passive animal in sight, whichever gives the raw meat
        let pooled = self.pooled && is_raw_meat(item);
        let mobs = if pooled { MEAT_SPECIES.iter().map(|m| m.to_string()).collect() } else { source.mobs.iter().map(|m| m.to_string()).collect() };
        let action = super::graph::Action::Hunt {
            item: item.into(),
            count,
            mobs,
            kills,
            hostile: source.hostile,
            seconds: kills * source.secs_per_kill(),
            pooled,
        };
        let id = self.push(action, super::solve::Deps::new());
        self.add_lot(item, count, Some(id));
    }
}
