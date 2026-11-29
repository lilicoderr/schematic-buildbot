//! Supply chests and side trips. The bot only leaves its planned cell for a place from which a
//! ground route leads back (jumps of one up, so a two or three block drop is one way).

use super::needs::Stock;
use crate::nav::{cell_feet, Cell};
use crate::survival::act::click::Click;
use crate::survival::act::error::{fail, Result};
use crate::survival::act::ids::{MENU_CHEST_DOUBLE, MENU_CHEST_SINGLE};
use crate::survival::act::inventory::STORAGE;
use crate::survival::act::pickup::touches;
use crate::survival::act::Hands;
use crate::world::BlockPos;
use std::time::Duration;

const CHESTS: [i32; 2] = [MENU_CHEST_SINGLE, MENU_CHEST_DOUBLE];
const SEARCH_NODES: usize = 20_000;

/// The nearest cell satisfying `goal` that the bot can walk to and come back from.
pub fn round_trip(h: &Hands, goal: &dyn Fn(Cell) -> bool) -> Option<Cell> {
    let t = h.terrain();
    let home = h.cell();
    let there = t.route(home, &|c| (c == home || t.can_stand(c)) && goal(c), 39, SEARCH_NODES)?;
    let end = *there.last()?;
    t.route(end, &|c| c == home, 39, SEARCH_NODES)?;
    Some(end)
}

/// Walk to a cell from which `chest` is in reach and sight, with a way back.
pub fn reachable(h: &Hands, chest: BlockPos) -> Option<Cell> {
    round_trip(h, &|c| {
        let inside = (c.0, c.2) == (chest.x, chest.z);
        !inside && h.sight_from(cell_feet(c), chest).is_some()
    })
}

pub fn go_to(h: &mut Hands, cell: Cell) -> Result<()> {
    if h.cell() != cell && !h.walk_to_goal(&|_, c| c == cell)? {
        return fail(format!("no ground route to {cell:?}"));
    }
    Ok(())
}

fn open_chest(h: &mut Hands, chest: BlockPos) -> Result<()> {
    let Some(stand) = reachable(h, chest) else {
        return fail(format!("no ground route to the chest at {chest:?} and back"));
    };
    go_to(h, stand)?;
    h.open_menu(chest, &CHESTS).map(drop)
}

/// The chest's own slots in the open window.
fn chest_slots(h: &Hands) -> std::ops::Range<usize> {
    0..h.inv.window().slots.len().saturating_sub(STORAGE)
}

/// What the chest holds. The bot ends up beside the chest.
pub fn look_into(h: &mut Hands, chest: BlockPos, stock: &mut Stock) -> Result<()> {
    open_chest(h, chest)?;
    for i in chest_slots(h) {
        if let Some(s) = h.inv.window().slots[i] {
            *stock.entry(h.item_name(s.item).to_string()).or_default() += s.count as u32;
        }
    }
    h.close_container()
}

/// Items carried right now.
pub fn carried(h: &Hands) -> Stock {
    let mut stock = Stock::new();
    for s in h.inv.player.slots[9..45].iter().flatten() {
        *stock.entry(h.item_name(s.item).to_string()).or_default() += s.count as u32;
    }
    stock
}

/// Take whole stacks out of the chests until the inventory holds each wanted count, in list
/// order, as far as the chests and the free slots go. The bot ends up beside a chest.
pub fn withdraw(h: &mut Hands, chests: &[BlockPos], wanted: &[(String, u32)]) -> Result<u32> {
    let mut taken = 0;
    for &chest in chests {
        if wanted.iter().all(|(i, n)| h.count_of(i) >= *n as i32) {
            break;
        }
        open_chest(h, chest)?;
        for (item, n) in wanted {
            let Ok(id) = h.item_id(item) else { continue };
            while h.inv.count(id) < *n as i32 {
                let Some(slot) = chest_slots(h).find(|&i| h.inv.window().slots[i].is_some_and(|s| s.item == id)) else { break };
                let before = h.inv.count(id);
                h.click(slot, Click::Shift)?;
                let got = h.inv.count(id) - before;
                if got <= 0 {
                    break; // no room
                }
                taken += got as u32;
            }
        }
        h.close_container()?;
    }
    Ok(taken)
}

/// Pick up dropped `items` nearby where there is a way back, then return to where the bot stood.
pub fn fetch_drops(h: &mut Hands, items: &[i32], radius: f64) -> Result<()> {
    let home = h.cell();
    h.idle(Duration::from_millis(600))?;
    for id in h.drops.near(h.client.feet, radius, items) {
        let Some(at) = h.drops.items.get(&id).map(|d| d.pos) else { continue };
        let goal = [0.9, 0.5, 0.15].into_iter().find_map(|margin| round_trip(h, &|c| touches(cell_feet(c), at, margin)));
        let Some(cell) = goal else { continue };
        go_to(h, cell)?;
        h.wait(Duration::from_millis(900), |h| !h.drops.items.contains_key(&id))?;
        // the next one is judged from home again, so the way back stays proven
        go_to(h, home)?;
    }
    go_to(h, home)
}
