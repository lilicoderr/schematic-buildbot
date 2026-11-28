//! Ground walking over the loaded world (walk, one-block jumps, drops of at most three).

use super::error::{fail, Result};
use super::session::Hands;
use super::terrain::{self, terrain, RADIUS};
use crate::nav::{cell_feet, feet_cell, Cell, Terrain};
use crate::world::{eye_to_box, BlockPos, Face, Vec3, EYE_HEIGHT};

/// Reach the bot uses for survival clicks (the server allows 5.5, docs/RE/inventory_dig.md).
pub const SURVIVAL_REACH: f64 = 4.5;
const MAX_NODES: usize = 20_000;

pub fn eye_of(feet: Vec3) -> Vec3 {
    Vec3::new(feet.x, feet.y + EYE_HEIGHT, feet.z)
}

impl Hands {
    pub fn cell(&self) -> Cell {
        feet_cell(self.client.feet)
    }

    pub fn terrain(&self) -> Terrain {
        terrain(self.client.ver.tables, &self.client.chunks, self.cell())
    }

    /// Whether the block at `p` has a collision body (unloaded counts as solid).
    pub fn is_solid(&self, p: BlockPos) -> bool {
        self.block_name(p).is_none_or(|n| !terrain::is_passable(n) && !terrain::is_hazard(n))
    }

    /// A face of `target` that is in reach and in sight from `feet`.
    pub fn sight_from(&self, feet: Vec3, target: BlockPos) -> Option<(Face, Vec3)> {
        if eye_to_box(feet, target) > SURVIVAL_REACH {
            return None;
        }
        terrain::visible_face(&|p| self.is_solid(p), eye_of(feet), target)
    }

    /// Walk to the nearest standing cell satisfying `goal`; false if no ground route exists.
    pub fn walk_to_goal(&mut self, goal: &dyn Fn(&Self, Cell) -> bool) -> Result<bool> {
        for _ in 0..4 {
            self.idle(std::time::Duration::from_millis(60))?;
            let start = self.cell();
            let t = self.terrain();
            let ok = |c: Cell| (c == start || t.can_stand(c)) && goal(self, c);
            let Some(route) = t.route(start, &ok, RADIUS - 1, MAX_NODES) else { return Ok(false) };
            if route.len() == 1 {
                return Ok(true);
            }
            let end = route[route.len() - 1];
            // from the middle of the start cell, so no corner is clipped
            let centre = cell_feet(start);
            self.client.walk_to(centre.x, centre.z)?;
            self.client.walk_cells(&route)?;
            self.apply();
            self.alive()?;
            if self.cell() == end {
                return Ok(true);
            }
            // pushed back or knocked off the route: settle and plan again
            self.settle()?;
        }
        fail("walking keeps failing (the server pushes the bot back)")
    }

    /// Fall onto whatever carries the bot if nothing is under its feet.
    pub fn settle(&mut self) -> Result<()> {
        let mut y = self.client.feet.y;
        let (x, z) = (self.client.feet.x, self.client.feet.z);
        // the footprint is 0.6 wide: any solid block under a corner carries it
        let carried = |h: &Self, floor: i32| {
            [-0.3, 0.3].iter().any(|dx| [-0.3, 0.3].iter().any(|dz| h.is_solid(BlockPos::new((x + dx).floor() as i32, floor, (z + dz).floor() as i32))))
        };
        let mut floor = (y - 1e-6).floor() as i32;
        for _ in 0..16 {
            if carried(self, floor) {
                break;
            }
            y = f64::from(floor);
            floor -= 1;
        }
        if y < self.client.feet.y - 1e-6 {
            self.client.fall_to(y)?;
            self.apply();
        }
        self.alive()
    }

    /// Walk until `target` is in reach and in sight; the bot never stands on top of it.
    pub fn approach(&mut self, target: BlockPos) -> Result<bool> {
        self.walk_to_goal(&|h, c| {
            let under_feet = c.0 == target.x && c.2 == target.z && c.1 > target.y;
            let inside = c.0 == target.x && c.2 == target.z && (c.1 == target.y || c.1 + 1 == target.y);
            !under_feet && !inside && h.sight_from(cell_feet(c), target).is_some()
        })
    }

    /// Nearest blocks of one of `names` around the bot (loaded chunks only), nearest first.
    pub fn find_blocks(&self, names: &[&str], radius: i32, limit: usize) -> Vec<BlockPos> {
        let (cx, cy, cz) = self.cell();
        let mut found = Vec::new();
        for x in cx - radius..=cx + radius {
            for z in cz - radius..=cz + radius {
                for y in cy - 6..=cy + 10 {
                    let p = BlockPos::new(x, y, z);
                    if self.block_name(p).is_some_and(|n| names.contains(&n)) {
                        found.push(p);
                    }
                }
            }
        }
        let eye = eye_of(self.client.feet);
        found.sort_by(|a, b| eye.dist(a.center()).total_cmp(&eye.dist(b.center())));
        found.truncate(limit);
        found
    }
}
