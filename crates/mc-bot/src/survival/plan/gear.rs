//! The solver's gathering side: tools and their durability, stations and furnace fuel.

use super::data::Data;
use super::graph::{Action, ToolUse};
use super::solve::{Deps, OwnedTool, Solver};
use super::sources::GatherSource;
use super::tools::{self, DigMods, ToolKind};

/// Blocks a plan keeps in place: never burned as fuel.
const STATIONS: [&str; 4] = ["crafting_table", "furnace", "smithing_table", "chest"];

/// A speed tool is only made when it saves at least this much digging (one minute).
const WORTH_TICKS: u64 = 1200;
/// From this many blocks on, a stone tool is made instead of a wooden one.
const STONE_FROM: u32 = 16;

impl Solver {
    pub fn gather(&mut self, item: &str, source: &GatherSource, count: u32) {
        let data = Data::get();
        let block = source.blocks[0];
        let breaks = (f64::from(count) / f64::from(source.per_block) - 1e-4).ceil().max(1.0) as u32;
        // Instantly broken blocks do not wear tools.
        let wear = if data.blocks.get(block).is_some_and(|b| b.hardness > 0.0) { breaks } else { 0 };
        let mut deps = Deps::new();
        let tool = match source.needs {
            Some((kind, tier)) => {
                let better = kind != ToolKind::Shears && tier == 0 && breaks >= STONE_FROM && self.may_make_extra_tool();
                let tier = if better { 1 } else { tier };
                let held = self.ensure_tool(kind, tier, wear.max(1), &mut deps);
                Some(ToolUse { item: held, required: true })
            }
            None => self.speed_tool(block, breaks, wear, &mut deps).map(|item| ToolUse { item, required: false }),
        };
        let each = tools::dig_ticks(block, tool.as_ref().map(|t| t.item.as_str()), DigMods::default()).unwrap_or(0);
        let action = Action::Gather {
            item: item.into(),
            count,
            blocks: source.blocks.iter().map(|b| b.to_string()).collect(),
            breaks,
            random_drop: source.per_block.fract() > 1e-3,
            tool,
            dimension: source.dimension,
            dig_ticks: u64::from(each) * u64::from(breaks),
        };
        let id = self.push(action, deps);
        self.add_lot(item, count, Some(id));
    }

    /// Not while a tool, or something a stone tool is made with, is itself being made.
    fn may_make_extra_tool(&self) -> bool {
        !self.busy.iter().any(|b| tools::tool_of(b).is_some() || b == "stick" || b == "crafting_table" || b.ends_with("_planks"))
    }

    /// A tool that is optional: a held one that lasts the whole job, or a stone one when the
    /// digging time it saves pays for it.
    fn speed_tool(&mut self, block: &str, breaks: u32, wear: u32, deps: &mut Deps) -> Option<String> {
        let kind = Data::get().blocks.get(block)?.mineable.first().and_then(|k| ToolKind::from_name(k))?;
        if wear == 0 {
            return None;
        }
        let lasts = |t: &&OwnedTool| tools::tool_of(&t.item).is_some_and(|x| x.0 == kind) && t.uses >= wear;
        if self.tools.iter().any(|t| lasts(&t)) {
            return Some(self.ensure_tool(kind, 0, wear, deps));
        }
        let ticks = |tool: Option<&str>| u64::from(tools::dig_ticks(block, tool, DigMods::default()).unwrap_or(0));
        let stone = kind.item(1);
        let saved = ticks(None).saturating_sub(ticks(Some(&stone))) * u64::from(breaks);
        (saved >= WORTH_TICKS && self.may_make_extra_tool()).then(|| self.ensure_tool(kind, 1, wear, deps))
    }

    /// Reserves `uses` blocks of durability on tools of `kind` and at least harvest level `tier`,
    /// crafting as many as that takes. Returns the first tool drawn on.
    pub fn ensure_tool(&mut self, kind: ToolKind, tier: u8, mut uses: u32, deps: &mut Deps) -> String {
        let mut first: Option<String> = None;
        loop {
            let adequate = self
                .tools
                .iter_mut()
                .filter(|t| t.uses > 0 && tools::tool_of(&t.item).is_some_and(|x| x.0 == kind && x.1 >= tier))
                .min_by_key(|t| tools::tool_of(&t.item).map_or(0, |x| x.1));
            if let Some(t) = adequate {
                let n = t.uses.min(uses);
                t.uses -= n;
                uses -= n;
                deps.extend(t.made_by.iter().copied());
                first.get_or_insert_with(|| t.item.clone());
                if uses == 0 {
                    return first.unwrap_or_default();
                }
                continue;
            }
            let item = kind.item(tier);
            let mut made_by = Deps::new();
            self.acquire(&item, 1, &mut made_by);
            let durability = Data::get().durability(&item).max(1);
            self.tools.push(OwnedTool { item, uses: durability, made_by });
        }
    }

    /// Makes sure a crafting table, furnace or smithing table exists; the task depends on it.
    pub fn station(&mut self, name: &str, deps: &mut Deps) {
        if !self.stations.contains_key(name) {
            let mut made_by = Deps::new();
            self.acquire(name, 1, &mut made_by);
            self.stations.insert(name.into(), made_by);
        }
        deps.extend(self.stations[name].iter().copied());
    }

    /// Fuel for `ticks` of smelting: one kind already carried if it is enough, else coal.
    pub fn fuel(&mut self, ticks: u64, deps: &mut Deps) -> (String, u32) {
        let data = Data::get();
        let units = |burn: u32| ticks.div_ceil(u64::from(burn.max(1))) as u32;
        let carried = |s: &Self, item: &str| -> u32 {
            s.lots.get(item).map_or(0, |l| l.iter().filter(|l| l.source.is_none()).map(|l| l.count).sum())
        };
        // a station is never burned: a crafting table placed nearby is in `have` but not in the bag
        let preferred = ["coal", "charcoal"].into_iter().chain(data.fuels.keys().copied().filter(|f| !STATIONS.contains(f)));
        let held = preferred
            .filter_map(|f| data.fuels.get(f).map(|&burn| (f, units(burn))))
            .find(|&(f, n)| data.durability(f) == 0 && f != "lava_bucket" && carried(self, f) >= n);
        let spare = if self.no_coal { ("oak_log", 300) } else { ("coal", 1600) };
        let (fuel, n) = held.unwrap_or((spare.0, units(data.fuels.get(spare.0).copied().unwrap_or(spare.1))));
        self.acquire(fuel, n, deps);
        (fuel.into(), n)
    }
}
