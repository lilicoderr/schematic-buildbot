//! A full inventory (what to throw away) and the food loop (what to do about hunger). Pure.

use super::ctx::SCAFFOLD;
use crate::survival::plan::Inventory;
use std::collections::BTreeSet;

/// Building blocks kept for bridging and pillaring.
pub const RESERVE: u32 = 64;
const WASTE: [&str; 5] = ["spider_eye", "poisonous_potato", "gravel", "flint", "pufferfish"];

/// What to throw away when there is no chest: building blocks beyond the reserve (all kinds
/// together) and waste, never what the plan needs.
pub fn junk(inv: &Inventory, needed: &BTreeSet<String>) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    let mut kept = 0;
    for name in SCAFFOLD.iter().rev() {
        let have = inv.items.get(*name).copied().unwrap_or(0);
        let keep = have.min(RESERVE - kept);
        kept += keep;
        if have > keep && !needed.contains(*name) {
            out.push((name.to_string(), have - keep));
        }
    }
    for w in WASTE {
        match inv.items.get(w) {
            Some(&n) if n > 0 && !needed.contains(w) => out.push((w.to_string(), n)),
            _ => {}
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Food {
    Fine,
    Eat,
    /// Cook this raw item (furnace and fuel permitting).
    Cook(&'static str),
    Plant,
    Hunt,
    Forage,
}

pub const RAW: [&str; 7] =["beef", "porkchop", "mutton", "chicken", "rabbit", "cod", "salmon"];
pub const READY: [&str; 12] = [
    "cooked_beef", "cooked_porkchop", "cooked_mutton", "cooked_chicken", "cooked_rabbit", "cooked_cod",
    "cooked_salmon", "bread", "baked_potato", "carrot", "apple", "golden_carrot",
];

/// The next thing for food, from hunger (20 full) and what is carried or seen.
pub fn food_step(inv: &Inventory, food: i32, animals_near: bool, farmland_near: bool) -> Food {
    let has = |n: &str| inv.items.get(n).is_some_and(|c| *c > 0);
    let ready = READY.iter().filter(|n| has(n)).map(|n| inv.items[*n]).sum::<u32>();
    if food <= 14 && ready > 0 {
        return Food::Eat;
    }
    if let Some(raw) = RAW.iter().find(|n| has(n)) {
        return Food::Cook(raw);
    }
    if ready >= 3 && food > 14 {
        return Food::Fine;
    }
    if animals_near {
        return Food::Hunt;
    }
    let seed = ["wheat_seeds", "carrot", "potato"].iter().any(|s| inv.items.get(*s).is_some_and(|c| *c > 0));
    if seed && farmland_near {
        return Food::Plant;
    }
    if food > 14 { Food::Fine } else { Food::Forage }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv(items: &[(&str, u32)]) -> Inventory {
        let mut i = Inventory::default();
        for (n, c) in items {
            i.add(n, *c, None);
        }
        i
    }

    #[test]
    fn junk_keeps_the_reserve_and_what_is_needed() {
        let have = inv(&[("cobblestone", 200), ("dirt", 30), ("rotten_flesh", 5), ("gravel", 9), ("iron_ingot", 3)]);
        let none = BTreeSet::new();
        let j = junk(&have, &none);
        let get = |n: &str| j.iter().find(|x| x.0 == n).map(|x| x.1);
        assert_eq!(get("cobblestone"), Some(136));
        assert_eq!(get("dirt"), Some(30));
        // owner's rule: rotten flesh is food, kept
        assert_eq!(get("rotten_flesh"), None);
        assert_eq!(get("iron_ingot"), None);
        let needed = BTreeSet::from(["cobblestone".to_string(), "gravel".to_string()]);
        let j = junk(&have, &needed);
        assert!(j.iter().all(|x| x.0 != "cobblestone" && x.0 != "gravel"));
    }

    #[test]
    fn food_loop_order() {
        assert_eq!(food_step(&inv(&[("bread", 2)]), 10, false, false), Food::Eat);
        assert_eq!(food_step(&inv(&[("beef", 4)]), 20, false, false), Food::Cook("beef"));
        assert_eq!(food_step(&inv(&[]), 12, true, false), Food::Hunt);
        assert_eq!(food_step(&inv(&[("wheat_seeds", 3)]), 12, false, true), Food::Plant);
        assert_eq!(food_step(&inv(&[]), 12, false, false), Food::Forage);
        assert_eq!(food_step(&inv(&[]), 20, false, false), Food::Fine);
        assert_eq!(food_step(&inv(&[("cooked_beef", 5)]), 20, true, false), Food::Fine);
    }
}
