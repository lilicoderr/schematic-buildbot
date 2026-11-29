//! The restock rules on a simulated inventory and chests, over whole shipped blueprints.

use super::*;
use crate::survival::build::excursion::{safe_steps, takes_items};
use crate::survival::build::needs::needs;
use crate::watchdog::watchdog;

/// Stacks of (item, count).
type Slots = Vec<Option<(String, u32)>>;

/// 36 inventory slots and some chests. Moving works like the live one: whole stacks, merged
/// into part stacks first.
struct Pantry {
    own: Slots,
    chests: Vec<Slots>,
    /// Whether the chests can be walked to from where the build is now.
    reach: bool,
}

/// Shift-click `from[i]` into `to`; whether anything moved.
fn shift(from: &mut Slots, i: usize, to: &mut Slots) -> u32 {
    let Some((item, mut left)) = from[i].take() else { return 0 };
    let (max, before) = (u32::from(max_stack(&item)), left);
    for s in to.iter_mut().flatten().filter(|s| s.0 == item) {
        let n = left.min(max.saturating_sub(s.1));
        s.1 += n;
        left -= n;
    }
    if let Some(free) = to.iter_mut().find(|s| s.is_none()).filter(|_| left > 0) {
        *free = Some((item.clone(), left));
        left = 0;
    }
    from[i] = (left > 0).then_some((item, left));
    before - left
}

fn total(slots: &Slots, item: &str) -> u32 {
    slots.iter().flatten().filter(|s| s.0 == item).map(|s| s.1).sum()
}

fn find(slots: &Slots, item: &str) -> Option<usize> {
    slots.iter().position(|s| s.as_ref().is_some_and(|s| s.0 == item))
}

impl Stores for Pantry {
    fn count(&self, item: &str) -> u32 {
        total(&self.own, item)
    }
    fn held(&self) -> Stock {
        let mut out = Stock::new();
        for (item, n) in self.own.iter().flatten() {
            *out.entry(item.clone()).or_default() += n;
        }
        out
    }
    fn can_restock(&mut self) -> bool {
        self.reach
    }
    fn exchange(&mut self, load: &Load) -> Result<u32> {
        assert!(self.reach, "a trip from where there is no way to the chests");
        for chest in &mut self.chests {
            for (item, keep) in &load.put_away {
                while total(&self.own, item) > *keep {
                    let Some(i) = find(&self.own, item) else { break };
                    if shift(&mut self.own, i, chest) == 0 {
                        break;
                    }
                }
            }
        }
        let mut taken = 0;
        for chest in &mut self.chests {
            for (item, n) in &load.take {
                while total(&self.own, item) < *n {
                    let Some(i) = find(chest, item) else { break };
                    let moved = shift(chest, i, &mut self.own);
                    if moved == 0 {
                        break;
                    }
                    taken += moved;
                }
            }
        }
        Ok(taken)
    }
}

impl Pantry {
    /// `stock` spread over three chests with room to spare.
    fn new(stock: &Stock) -> Pantry {
        let mut chests: Vec<Slots> = vec![Vec::new(); 3];
        let mut turn = 0;
        for (item, &n) in stock {
            let mut left = n;
            while left > 0 {
                let take = left.min(u32::from(max_stack(item)));
                chests[turn % 3].push(Some((item.clone(), take)));
                left -= take;
                turn += 1;
            }
        }
        chests.iter_mut().for_each(|c| c.resize(c.len() + 40, None));
        Pantry { own: vec![None; 36], chests, reach: true }
    }

    fn spend(&mut self, item: &str) {
        let i = find(&self.own, item).expect("ensure() promised the item");
        let s = self.own[i].as_mut().unwrap();
        s.1 -= 1;
        if s.1 == 0 {
            self.own[i] = None;
        }
    }
}

fn shipped(name: &str) -> Plan {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../blueprints").join(name);
    let schem = crate::fetch::parse(&crate::fetch::fetch(path.to_str().unwrap()).unwrap()).unwrap();
    crate::slice::slice_survival(&schem, (0, 64, 0), 767).unwrap()
}

/// The whole stock the up-front check asks for, and not one item more.
fn exact_stock(plan: &Plan) -> Stock {
    let n = needs(plan, &|i| crate::version::DEFAULT.tables.item_id(i).is_some());
    assert!(n.unsupported.is_empty(), "{:?}", n.unsupported);
    let mut stock = n.blocks.clone();
    *stock.entry("dirt".into()).or_default() += n.scaffold_required();
    stock.retain(|_, c| *c > 0);
    stock
}

/// Run every step's restock and consumption; dropped scaffold is never recovered.
fn build(plan: &Plan, pantry: &mut Pantry) -> std::result::Result<u32, String> {
    let safe = safe_steps(plan);
    let mut supply = Supply { plan, scaffold: "dirt", trips: 0, quiet_until: 0, safe: safe.clone() };
    supply.trip(pantry, 0).map_err(|e| e.to_string())?;
    for (i, st) in plan.steps.iter().enumerate() {
        if !takes_items(st) {
            continue;
        }
        pantry.reach = safe[i];
        supply.ensure(pantry, i).map_err(|e| format!("step {}: {e}", i + 1))?;
        let mut items = step_items(st);
        if matches!(st, Step::Support { .. } | Step::Pillar(_)) {
            items.push(("dirt".into(), 1));
        }
        for (item, n) in items {
            (0..n).for_each(|_| pantry.spend(&item));
        }
    }
    Ok(supply.trips)
}

#[test]
fn the_shipped_blueprints_build_from_exactly_the_checked_stock() {
    let _bound = watchdog(170);
    for name in ["factory-small.schem", "cottage.txt", "stair-tower.txt"] {
        let plan = shipped(name);
        let trips = build(&plan, &mut Pantry::new(&exact_stock(&plan))).unwrap_or_else(|e| panic!("{name}: {e}"));
        println!("{name}: {trips} chest trips");
    }
}

#[test]
fn a_crowded_inventory_is_cleared_into_the_chests() {
    let _bound = watchdog(170);
    let plan = shipped("factory-small.schem");
    let mut stock = exact_stock(&plan);
    let mut pantry_own: Slots = vec![None; 36];
    // a tool, junk in many slots, and far too much of what the build needs last
    pantry_own[0] = Some(("stone_pickaxe".into(), 1));
    pantry_own.iter_mut().skip(1).take(20).for_each(|s| *s = Some(("poppy".into(), 1)));
    let last = plan.steps.iter().rev().find_map(|s| step_items(s).pop()).unwrap().0;
    for slot in pantry_own.iter_mut().skip(21) {
        let n = stock.get(&last).copied().unwrap_or(0).min(u32::from(max_stack(&last)));
        if n > 0 {
            *slot = Some((last.clone(), n));
            *stock.get_mut(&last).unwrap() -= n;
        }
    }
    stock.retain(|_, c| *c > 0);
    let mut pantry = Pantry::new(&stock);
    pantry.own = pantry_own;
    build(&plan, &mut pantry).unwrap();
    assert_eq!(pantry.count("stone_pickaxe"), 1, "tools stay in the pockets");
}

#[test]
fn nothing_goes_back_while_everything_fits() {
    let plan = shipped("cottage.txt");
    let held: Stock = [("poppy".to_string(), 3), ("dirt".to_string(), 200)].into();
    let load = load_for(&plan, plan.steps.len(), "dirt", &held);
    assert_eq!(load, Load::default());
}
