//! Mining plans that dig little: follow a vein, mine ores in tier order, step down safely,
//! and light tunnels. Pure over a block view.

use super::ground::{falls, liquid};
use super::safety::View;
use crate::nav::Cell;
use crate::world::BlockPos;
use std::collections::{HashSet, VecDeque};

/// The most blocks one vein is followed for.
pub const VEIN_MAX: usize = 48;
/// Tunnel blocks between torches (light 7 or less spawns mobs; a torch lights 13 blocks).
pub const TORCH_GAP: u32 = 8;

/// The lowest tool tier that harvests an ore, with its worth (higher: wanted sooner).
pub fn ore_tier(block: &str) -> Option<(u8, u32)> {
    let base = block.strip_prefix("deepslate_").unwrap_or(block);
    Some(match base {
        "coal_ore" => (0, 1),
        "copper_ore" => (1, 1),
        "iron_ore" => (1, 3),
        "lapis_ore" => (1, 2),
        "gold_ore" => (2, 3),
        "redstone_ore" => (2, 2),
        "diamond_ore" => (2, 5),
        "emerald_ore" => (2, 4),
        "ancient_debris" => (3, 6),
        _ => return None,
    })
}

/// Ores the tool can harvest, most worth first (ties: the closer one, as given).
pub fn mining_order<'a>(seen: &[&'a str], tier: u8) -> Vec<&'a str> {
    let mut out: Vec<&str> = seen.iter().copied().filter(|b| ore_tier(b).is_some_and(|t| t.0 <= tier)).collect();
    out.sort_by_key(|b| std::cmp::Reverse(ore_tier(b).map_or(0, |t| t.1)));
    out
}

/// The connected blocks of the same ore as `start` (diagonals count), nearest first, never
/// through blocks that `ok` refuses. Digging them one after another needs little extra tunnel.
pub fn vein(view: &View, start: BlockPos, ok: &dyn Fn(BlockPos) -> bool) -> Vec<BlockPos> {
    let Some(kind) = view(start).filter(|b| ore_tier(b).is_some()) else { return Vec::new() };
    let base = |b: &str| b.strip_prefix("deepslate_").unwrap_or(b).to_string();
    let want = base(kind);
    let same = |b: &str| base(b) == want;
    let (mut seen, mut queue, mut out) = (HashSet::from([start]), VecDeque::from([start]), Vec::new());
    while let Some(p) = queue.pop_front() {
        if out.len() >= VEIN_MAX {
            break;
        }
        if ok(p) {
            out.push(p);
        }
        for (dx, dy, dz) in (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z)))) {
            let q = BlockPos::new(p.x + dx, p.y + dy, p.z + dz);
            if view(q).is_some_and(same) && seen.insert(q) {
                queue.push_back(q);
            }
        }
    }
    out
}

/// A staircase step down: dig the cell ahead and the one under it, never the floor under the
/// feet. Safe when the new floor and the two blocks below it are known, solid and dry.
pub fn stair_down(view: &View, feet: Cell, dir: (i32, i32)) -> Option<Cell> {
    let to = (feet.0 + dir.0, feet.1 - 1, feet.2 + dir.1);
    let solid = |y: i32| view(BlockPos::new(to.0, y, to.2)).is_some_and(|b| !liquid(b) && !super::ground::passable(b));
    let known_dry = |p: BlockPos| view(p).is_some_and(|b| !liquid(b));
    let (ahead, head) = (BlockPos::new(to.0, to.1 + 1, to.2), BlockPos::new(to.0, to.1 + 2, to.2));
    let ceiling = BlockPos::new(to.0, to.1 + 3, to.2);
    // two solid blocks below the new feet cell: no pit and no lava pocket one deeper
    let floor_ok = solid(to.1 - 1) && solid(to.1 - 2);
    let above_ok = view(ceiling).is_some_and(|b| !liquid(b) && !falls(b));
    (floor_ok && above_ok && known_dry(BlockPos::new(to.0, to.1, to.2)) && known_dry(ahead) && known_dry(head)).then_some(to)
}

pub fn torch_due(blocks_since_light: u32, torches: u32) -> bool {
    torches > 0 && blocks_since_light >= TORCH_GAP
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32, z: i32) -> BlockPos {
        BlockPos::new(x, y, z)
    }

    #[test]
    fn tier_gates_and_orders_the_ores() {
        let seen = ["coal_ore", "gold_ore", "iron_ore", "deepslate_diamond_ore", "dirt"];
        assert_eq!(mining_order(&seen, 0), ["coal_ore"]);
        assert_eq!(mining_order(&seen, 1), ["iron_ore", "coal_ore"]);
        assert_eq!(mining_order(&seen, 2), ["deepslate_diamond_ore", "gold_ore", "iron_ore", "coal_ore"]);
    }

    #[test]
    fn a_vein_follows_diagonals_and_stops_at_other_blocks() {
        let view = |q: BlockPos| {
            let ore = [(0, 5, 0), (1, 5, 0), (2, 6, 1), (2, 6, 2), (9, 5, 0)];
            Some(if ore.contains(&(q.x, q.y, q.z)) { "iron_ore" } else { "stone" })
        };
        let v = vein(&view, p(0, 5, 0), &|_| true);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0], p(0, 5, 0));
        assert!(!v.contains(&p(9, 5, 0)));
        // blocks the caller refuses are skipped but not followed through
        let v = vein(&view, p(0, 5, 0), &|q| q != p(1, 5, 0));
        assert_eq!(v.len(), 3);
        assert!(vein(&view, p(5, 5, 5), &|_| true).is_empty());
    }

    #[test]
    fn stairs_down_never_straight_and_never_into_liquid() {
        let ground = |lava_at: Option<i32>| move |q: BlockPos| Some(if Some(q.y) == lava_at { "lava" } else if q.y >= 64 { "air" } else { "stone" });
        // feet at y 64: the step ahead goes to y 63 with stone two deep below it
        assert_eq!(stair_down(&ground(None), (0, 64, 0), (1, 0)), Some((1, 63, 0)));
        // lava two below the new feet cell: refused
        assert_eq!(stair_down(&ground(Some(61)), (0, 64, 0), (1, 0)), None);
        // unknown chunk: refused
        assert_eq!(stair_down(&|_| None, (0, 64, 0), (1, 0)), None);
    }

    #[test]
    fn torches_every_few_blocks() {
        assert!(!torch_due(7, 5) && torch_due(8, 5) && !torch_due(20, 0));
    }
}
