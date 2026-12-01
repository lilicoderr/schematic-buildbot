//! Walking around pillars: a straight line when it is free, else a bounded A* over the island's
//! cells, and the farthest waypoint of its path that a straight walk still reaches.

use crate::survival::combat::grid::Grid;
use crate::world::{BlockPos, Vec3};
use std::collections::{BinaryHeap, HashMap};

/// Most cells opened per search.
const BUDGET: usize = 6000;

fn free(grid: &dyn Grid, x: i32, y: i32, z: i32) -> bool {
    !grid.kind(BlockPos::new(x, y, z)).is_solid() && !grid.kind(BlockPos::new(x, y + 1, z)).is_solid() && grid.kind(BlockPos::new(x, y - 1, z)).is_solid()
}

/// A straight walk from `a` to `b` over free, floored cells (sampled every 0.4 blocks).
pub fn straight_ok(grid: &dyn Grid, a: Vec3, b: Vec3) -> bool {
    let y = a.y.floor() as i32;
    let n = (a.horiz_dist(b) / 0.4).ceil().max(1.0) as i32;
    (0..=n).all(|i| {
        let f = f64::from(i) / f64::from(n);
        free(grid, (a.x + (b.x - a.x) * f).floor() as i32, y, (a.z + (b.z - a.z) * f).floor() as i32)
    })
}

/// The next point to walk toward on the way to `to`.
pub fn next_step(grid: &dyn Grid, feet: Vec3, to: Vec3) -> Vec3 {
    let y = feet.y.floor() as i32;
    if !grid.kind(BlockPos::new(feet.x.floor() as i32, y - 1, feet.z.floor() as i32)).is_solid() || straight_ok(grid, feet, to) {
        return to;
    }
    let start = (feet.x.floor() as i32, feet.z.floor() as i32);
    let goal = (to.x.floor() as i32, to.z.floor() as i32);
    let h = |c: (i32, i32)| f64::from((c.0 - goal.0).abs().max((c.1 - goal.1).abs()));
    let mut open = BinaryHeap::new();
    let mut best: HashMap<(i32, i32), f64> = HashMap::new();
    let mut came: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    open.push((std::cmp::Reverse((h(start) * 100.0) as i64), start));
    best.insert(start, 0.0);
    let mut opened = 0;
    while let Some((_, c)) = open.pop() {
        if c == goal {
            let mut path = vec![c];
            let mut at = c;
            while let Some(&p) = came.get(&at) {
                path.push(p);
                at = p;
            }
            path.reverse();
            // the farthest waypoint a straight walk still reaches
            let pt = |c: (i32, i32)| Vec3::new(f64::from(c.0) + 0.5, feet.y, f64::from(c.1) + 0.5);
            let far = path.iter().rev().find(|&&w| straight_ok(grid, feet, pt(w))).copied().unwrap_or(path.get(1).copied().unwrap_or(goal));
            return pt(far);
        }
        opened += 1;
        if opened > BUDGET {
            break;
        }
        let g = best[&c];
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let n = (c.0 + dx, c.1 + dz);
            let diag = dx != 0 && dz != 0;
            if !free(grid, n.0, y, n.1) || (diag && !(free(grid, c.0 + dx, y, c.1) && free(grid, c.0, y, c.1 + dz))) {
                continue;
            }
            let cost = g + if diag { 1.414 } else { 1.0 };
            if best.get(&n).is_none_or(|&b| cost < b) {
                best.insert(n, cost);
                came.insert(n, c);
                open.push((std::cmp::Reverse(((cost + h(n)) * 100.0) as i64), n));
            }
        }
    }
    to
}

/// Most cells a reachability search opens.
const REACH_BUDGET: usize = 40_000;
/// Most bridges tried toward one goal.
pub const MAX_CROSSINGS: u32 = 6;

fn standable(grid: &dyn Grid, x: i32, y: i32, z: i32) -> bool {
    free(grid, x, y, z)
}

/// Whether a walk over solid floor (steps of one block up or down) leads from `from` to within two
/// blocks of `goal`'s column. A void gap or an unloaded edge stops it.
pub fn ground_reach(grid: &dyn Grid, from: Vec3, goal: Vec3) -> bool {
    let start = (from.x.floor() as i32, from.y.floor() as i32, from.z.floor() as i32);
    let (gx, gz) = (goal.x.floor() as i32, goal.z.floor() as i32);
    let mut seen = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    seen.insert(start);
    queue.push_back(start);
    while let Some((x, y, z)) = queue.pop_front() {
        if (x - gx).abs() <= 2 && (z - gz).abs() <= 2 {
            return true;
        }
        if seen.len() > REACH_BUDGET {
            return false;
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for dy in [0, 1, -1] {
                let n = (x + dx, y + dy, z + dz);
                if standable(grid, n.0, n.1, n.2) && seen.insert(n) {
                    queue.push_back(n);
                    break;
                }
            }
        }
    }
    false
}

/// Getting to the island at `goal`: nothing to do (`None`) once a ground walk reaches it, else a
/// walk to the edge cell facing it and a bridge across the gap from there. `crossings` counts the
/// bridges already tried; `Err` says why it cannot be done (the fight then carries on where it is).
pub fn approach(o: &super::Obs, goal: Vec3, crossings: u32) -> Result<Option<super::EndAct>, &'static str> {
    // in the air (a bridge leg or a pillar's jump): nothing to decide until the bot lands
    if !o.on_ground {
        return Ok(Some(super::EndAct::Idle));
    }
    let dir = crate::survival::moves::gap::direction(o.feet, goal);
    let (cx, cy, cz) = (o.feet.x.floor() as i32, o.feet.y.floor() as i32, o.feet.z.floor() as i32);
    // a solid block level with the feet, toward the goal: the walk cannot step onto it, so pillar
    // up beside it (a block under the feet, one jump at a time) until the top is level
    let wall_at_feet = o.grid.kind(BlockPos::new(cx + dir.0, cy, cz + dir.1)).is_solid();
    let wall_at_head = o.grid.kind(BlockPos::new(cx + dir.0, cy + 1, cz + dir.1)).is_solid();
    let far = o.feet.horiz_dist(goal) > 1.5;
    if far && wall_at_feet && o.blocks > 0 {
        return Ok(Some(super::EndAct::Rise { place: BlockPos::new(cx, cy, cz) }));
    }
    if ground_reach(o.grid, o.feet, goal) {
        return Ok(None);
    }
    // floor ahead: walk to the last cell of the platform first, so the bridge starts at the edge
    if o.grid.kind(BlockPos::new(cx + dir.0, cy - 1, cz + dir.1)).is_solid() && free(o.grid, cx + dir.0, cy, cz + dir.1) {
        return Ok(Some(super::EndAct::Walk { to: Vec3::new(f64::from(cx + dir.0) + 0.5, o.feet.y, f64::from(cz + dir.1) + 0.5) }));
    }
    // a wall of the island ahead, no gap to bridge: pillar up beside it while blocks last
    if wall_at_feet || wall_at_head {
        if o.blocks <= 0 {
            return Err("a wall of the island ahead and no blocks to pillar up beside it");
        }
        return Ok(Some(super::EndAct::Rise { place: BlockPos::new(cx, cy, cz) }));
    }
    if crossings >= MAX_CROSSINGS {
        return Err("the bridges did not reach the island");
    }
    match crate::survival::moves::gap::plan(o.grid, o.feet, goal, false, false, o.blocks) {
        Ok(_) => Ok(Some(super::EndAct::Cross { goal })),
        // the planner sees a floored cell next to the bot (a walk, or one step down onto floor): walk
        // onto it and look again from there; giving up here dropped the goal over the void
        Err("a ground path exists") => {
            let dir = crate::survival::moves::gap::direction(o.feet, goal);
            Ok(Some(super::EndAct::Walk { to: Vec3::new(f64::from(cx + dir.0) + 0.5, o.feet.y, f64::from(cz + dir.1) + 0.5) }))
        }
        Err(why) => Err(why),
    }
}
