//! Any tree will do. The planner works with oak; unless the blueprint names another wood, the
//! logs and planks the bot finds count as oak ones, and the real names are used when crafting.

use crate::survival::plan::Inventory;
use std::collections::BTreeMap;

pub const SPECIES: [&str; 8] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry"];
const KINDS: [&str; 2] = ["_log", "_planks"];

/// The wood kind ("_log" / "_planks") of a generic item the planner asks for.
fn generic(item: &str) -> Option<&'static str> {
    KINDS.into_iter().find(|k| item.strip_prefix("oak") == Some(*k))
}

#[derive(Debug, Clone, Default)]
pub struct Woods {
    /// Species that stand in for oak.
    pub alike: Vec<&'static str>,
}

impl Woods {
    /// Species the blueprint names keep their identity; if it names oak, nothing stands in.
    pub fn for_wanted(wanted: &BTreeMap<String, u32>) -> Woods {
        let named = |s: &str| {
            wanted.keys().any(|w| {
                let w = w.strip_prefix("stripped_").unwrap_or(w);
                // "oak_" must not claim "dark_oak_..."
                w.strip_prefix(s).is_some_and(|r| r.starts_with('_'))
            })
        };
        if named("oak") {
            return Woods::default();
        }
        Woods { alike: SPECIES.into_iter().filter(|s| *s != "oak" && !named(s)).collect() }
    }

    /// All real names that count as `item`, the item itself first.
    pub fn names(&self, item: &str) -> Vec<String> {
        let mut out = vec![item.to_string()];
        if let Some(kind) = generic(item) {
            out.extend(self.alike.iter().map(|s| format!("{s}{kind}")));
        }
        out
    }

    /// The inventory as the planner should see it.
    pub fn as_oak(&self, mut inv: Inventory) -> Inventory {
        for kind in KINDS {
            for s in &self.alike {
                if let Some(n) = inv.items.remove(&format!("{s}{kind}")) {
                    *inv.items.entry(format!("oak{kind}")).or_default() += n;
                }
            }
        }
        inv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn birch_counts_as_oak_unless_a_wood_is_named() {
        let free = Woods::for_wanted(&BTreeMap::from([("iron_ingot".into(), 3)]));
        let mut inv = Inventory::default();
        inv.add("birch_log", 3, None);
        inv.add("oak_log", 1, None);
        assert_eq!(free.as_oak(inv).items["oak_log"], 4);
        let dark = Woods::for_wanted(&BTreeMap::from([("dark_oak_door".into(), 1)]));
        assert!(!dark.alike.contains(&"dark_oak") && dark.alike.contains(&"birch"));
        assert!(Woods::for_wanted(&BTreeMap::from([("oak_door".into(), 1)])).alike.is_empty());
    }
}
