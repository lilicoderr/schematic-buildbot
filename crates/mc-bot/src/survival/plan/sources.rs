//! Where blocks give items: the gather options built from the natural blocks and their drops.

use super::data::{BlockFacts, Data, With};
use super::graph::Dimension;
use super::natural;
use super::tools::ToolKind;
use std::collections::{BTreeMap, BTreeSet};

/// Drops rarer than this per block are not worth gathering for.
const MIN_YIELD: f32 = 0.02;

#[derive(Debug, Clone)]
pub struct GatherSource {
    /// Interchangeable blocks, the best one first.
    pub blocks: Vec<&'static str>,
    /// Expected items per block of the best one.
    pub per_block: f32,
    pub dimension: Dimension,
    /// Relative cost of one item.
    pub cost: f32,
    /// Kind and lowest tier without which nothing drops.
    pub needs: Option<(ToolKind, u8)>,
}

/// How a natural block can give drops: `(tool needed, drop list to read)`.
fn harvest_ways(block: &str, facts: &BlockFacts) -> Vec<(Option<(ToolKind, u8)>, With)> {
    let mut ways = Vec::new();
    let kind = facts.mineable.first().and_then(|k| ToolKind::from_name(k));
    match (facts.requires_tool, kind) {
        (false, _) => ways.push((None, With::Normal)),
        (true, Some(kind)) => ways.push((Some((kind, facts.min_tier)), With::Normal)),
        // Cobweb and the like need a sword or shears; only shears are planned.
        (true, None) => {}
    }
    if facts.drops(With::Shears) != facts.drops(With::Normal) || (facts.requires_tool && block == "cobweb") {
        ways.push((Some((ToolKind::Shears, 0)), With::Shears));
    }
    ways
}

struct Candidate {
    block: &'static str,
    source: GatherSource,
}

/// Item → its best gather source.
pub fn gather_sources() -> BTreeMap<&'static str, GatherSource> {
    let data = Data::get();
    let mut found: BTreeMap<&'static str, Vec<Candidate>> = BTreeMap::new();
    for (block, dimension, effort) in natural::blocks() {
        let Some(facts) = data.blocks.get(block) else { continue };
        let mut seen = BTreeSet::new();
        for (needs, with) in harvest_ways(block, facts) {
            for (item, per_block) in facts.drops(with) {
                if per_block < MIN_YIELD || !seen.insert(item) {
                    continue;
                }
                let tool_cost = needs.map_or(0.0, |(k, t)| if k == ToolKind::Shears { 3.0 } else { 0.3 * f32::from(t + 1) });
                let cost = effort / per_block.min(4.0) + tool_cost;
                let source = GatherSource { blocks: vec![block], per_block, dimension, cost, needs };
                found.entry(item).or_default().push(Candidate { block, source });
            }
        }
    }
    found
        .into_iter()
        .map(|(item, mut all)| {
            all.sort_by(|a, b| a.source.cost.total_cmp(&b.source.cost).then(a.block.cmp(b.block)));
            let mut best = all[0].source.clone();
            for c in &all[1..] {
                let alike = c.source.dimension == best.dimension && c.source.needs == best.needs;
                if alike && c.source.cost <= best.cost * 1.6 {
                    best.blocks.push(c.block);
                }
            }
            (item, best)
        })
        .collect()
}

/// Items that a natural block gives only to Silk Touch.
pub fn silk_only() -> BTreeSet<&'static str> {
    let data = Data::get();
    natural::blocks()
        .filter_map(|(block, _, _)| data.blocks.get(block))
        .flat_map(|f| f.drops(With::SilkTouch))
        .map(|d| d.0)
        .collect()
}
