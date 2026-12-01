//! The starting inventory, and its text form (`--have`): one `item count` per line, `#` comments;
//! a worn tool may add its remaining uses as `@N` (`iron_pickaxe 1 @120`).

use super::data::Data;
use super::tools;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    pub items: BTreeMap<String, u32>,
    /// Tools with their remaining uses.
    pub tools: Vec<(String, u32)>,
}

impl Inventory {
    /// Adds `count` of an item; tools get `uses` each (default: new).
    pub fn add(&mut self, item: &str, count: u32, uses: Option<u32>) {
        let item = item.strip_prefix("minecraft:").unwrap_or(item);
        if tools::tool_of(item).is_some() {
            let uses = uses.unwrap_or_else(|| Data::get().durability(item));
            self.tools.extend((0..count).map(|_| (item.to_string(), uses)));
        } else {
            let have = self.items.entry(item.to_string()).or_default();
            *have = have.saturating_add(count);
        }
    }

    /// Adds everything in `other`, tools with their own uses.
    pub fn absorb(&mut self, other: Inventory) {
        for (item, count) in other.items {
            self.add(&item, count, None);
        }
        self.tools.extend(other.tools);
    }

    /// `Err((line number, line))` for the first line that cannot be read or names no item.
    pub fn parse(text: &str) -> Result<Inventory, (usize, String)> {
        let mut out = Inventory::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let bad = || (n + 1, line.to_string());
            let mut words = line.split(|c: char| c.is_whitespace() || c == '=' || c == ',').filter(|w| !w.is_empty());
            let name = words.next().ok_or_else(bad)?.trim_end_matches(':');
            let item = name.strip_prefix("minecraft:").unwrap_or(name);
            let (mut count, mut uses) = (1u32, None);
            for w in words {
                match w.strip_prefix('@') {
                    Some(u) => uses = Some(u.parse().map_err(|_| bad())?),
                    None => count = w.trim_start_matches(['x', ':']).parse().map_err(|_| bad())?,
                }
            }
            // The limit keeps a typo from planning (or allocating) millions of tools.
            if !Data::get().is_item(item) || count > 1_000_000 || (tools::tool_of(item).is_some() && count > 1000) {
                return Err(bad());
            }
            out.add(item, count, uses);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_counts_and_worn_tools() {
        let inv = Inventory::parse("# bag\nminecraft:cobblestone 70\noak_log: 3\nstone_pickaxe 2 @10\ncobblestone x2\ntorch\n").unwrap();
        assert_eq!(inv.items["cobblestone"], 72);
        assert_eq!((inv.items["oak_log"], inv.items["torch"]), (3, 1));
        assert_eq!(inv.tools, vec![("stone_pickaxe".to_string(), 10); 2]);
        assert_eq!(Inventory::parse("stone 1\nnot_an_item 3").unwrap_err().0, 2);
        assert!(Inventory::parse("stone many").is_err());
    }
}
