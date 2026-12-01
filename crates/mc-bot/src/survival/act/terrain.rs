//! The loaded world as walking terrain, and line of sight for clicks.

use crate::chunks::ChunkStore;
use crate::data::Tables;
use crate::nav::{is_standable_surface, Cell, Terrain};
use crate::world::{BlockPos, Face, Vec3};
use std::collections::HashSet;

/// Horizontal and vertical extent of the area searched around the bot.
pub const RADIUS: i32 = 40;
pub const HEIGHT: i32 = 12;

/// Blocks without a collision body: the bot walks and clicks through them.
pub fn is_passable(name: &str) -> bool {
    const EXACT: [&str; 20] = [
        "air", "cave_air", "void_air", "short_grass", "tall_grass", "fern", "large_fern", "dead_bush", "dandelion",
        "poppy", "blue_orchid", "allium", "azure_bluet", "oxeye_daisy", "cornflower", "lily_of_the_valley",
        "sugar_cane", "snow", "torch", "wall_torch",
    ];
    const PARTS: [&str; 3] = ["_sapling", "_tulip", "_mushroom"];
    EXACT.contains(&name) || (PARTS.iter().any(|p| name.ends_with(p)))
}

/// Blocks the bot must never walk into.
pub fn is_hazard(name: &str) -> bool {
    matches!(name, "water" | "lava" | "fire" | "soul_fire" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" | "powder_snow" | "sweet_berry_bush")
}

/// Cells next to lava, and cells on top of blocks that hurt to stand on, are avoided.
fn hurts_to_stand_on(name: &str) -> bool {
    matches!(name, "magma_block" | "cactus" | "campfire" | "soul_campfire")
}

pub fn block_at(tables: &Tables, chunks: &ChunkStore, p: BlockPos) -> Option<&'static str> {
    tables.block_of_state(chunks.state(p)?)
}

/// Terrain around `at`, from the server's chunk data. Unloaded cells block the way.
pub fn terrain(tables: &Tables, chunks: &ChunkStore, at: Cell) -> Terrain {
    terrain_within(tables, chunks, at, RADIUS)
}

/// [`terrain`] reaching `radius` cells out.
pub fn terrain_within(tables: &Tables, chunks: &ChunkStore, at: Cell, radius: i32) -> Terrain {
    let mut t = Terrain::new(i32::MIN, HashSet::new());
    t.sky_top = at.1 + HEIGHT;
    for x in at.0 - radius..=at.0 + radius {
        for z in at.2 - radius..=at.2 + radius {
            for y in at.1 - HEIGHT..=at.1 + HEIGHT {
                match block_at(tables, chunks, BlockPos::new(x, y, z)) {
                    None => t.add_block((x, y, z), false),
                    Some(n) if is_passable(n) => {}
                    Some(n) => {
                        // a bottom slab ends half a block up: standing "on" its cell would hover
                        let low = n.ends_with("_slab")
                            && crate::verify::difference(&format!("{n}[type=bottom]"), chunks.state(BlockPos::new(x, y, z)).map(|s| s as i32)).is_none();
                        let carries = !low && !is_hazard(n) && !hurts_to_stand_on(n) && is_standable_surface(n, None);
                        t.add_block((x, y, z), carries);
                    }
                }
            }
        }
    }
    t
}

/// A point on a face of `target` that the eye sees with nothing solid in between.
pub fn visible_face(solid: &dyn Fn(BlockPos) -> bool, eye: Vec3, target: BlockPos) -> Option<(Face, Vec3)> {
    const FACES: [Face; 6] = [Face::Up, Face::North, Face::South, Face::West, Face::East, Face::Down];
    FACES.into_iter().find_map(|face| visible_on(solid, eye, target, face).map(|spot| (face, spot)))
}

/// A given face of `target` that the eye sees, with the point to click on it. [`visible_face`]
/// names only the first visible face, which is not always the one a placement needs (a support's
/// top may be seen while the side toward the new block is the one to click).
pub fn visible_on(solid: &dyn Fn(BlockPos) -> bool, eye: Vec3, target: BlockPos, face: Face) -> Option<Vec3> {
    let c = target.center();
    let (dx, dy, dz) = face.offset();
    let point = Vec3::new(c.x + 0.5 * f64::from(dx), c.y + 0.5 * f64::from(dy), c.z + 0.5 * f64::from(dz));
    // the face must be turned toward the eye and not be covered
    let toward = (eye.x - point.x) * f64::from(dx) + (eye.y - point.y) * f64::from(dy) + (eye.z - point.z) * f64::from(dz);
    if toward <= 0.0 || solid(target.offset(face)) {
        return None;
    }
    // the middle of the face, else a spot nearer one of its corners
    const SPOTS: [(f64, f64); 5] = [(0.0, 0.0), (0.35, 0.35), (-0.35, 0.35), (0.35, -0.35), (-0.35, -0.35)];
    SPOTS.iter().find_map(|&(a, b)| {
        let spot = match (dx, dy) {
            (0, 0) => Vec3::new(point.x + a, point.y + b, point.z),
            (0, _) => Vec3::new(point.x + a, point.y, point.z + b),
            _ => Vec3::new(point.x, point.y + a, point.z + b),
        };
        clear_ray(solid, eye, spot, target).then_some(spot)
    })
}

/// No solid block other than `target` on the segment from `from` to `to`.
fn clear_ray(solid: &dyn Fn(BlockPos) -> bool, from: Vec3, to: Vec3, target: BlockPos) -> bool {
    let steps = (from.dist(to) / 0.05).ceil().max(1.0);
    (0..steps as u32).all(|i| {
        let f = f64::from(i) / steps;
        let at = |a: f64, b: f64| (a + (b - a) * f).floor() as i32;
        let p = BlockPos::new(at(from.x, to.x), at(from.y, to.y), at(from.z, to.z));
        p == target || !solid(p)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plants_are_passable_and_blocks_are_not() {
        assert!(is_passable("short_grass") && is_passable("oak_sapling") && is_passable("air"));
        assert!(!is_passable("stone") && !is_passable("water") && !is_passable("mushroom_stem"));
    }

    #[test]
    fn a_wall_hides_the_block_behind_it() {
        let target = BlockPos::new(4, 1, 0);
        let wall = move |p: BlockPos| p == target || (p.x == 2 && p.y < 4);
        let eye = Vec3::new(0.5, 1.62, 0.5);
        assert!(visible_face(&wall, eye, target).is_none());
        let open = move |p: BlockPos| p == target;
        let (face, _) = visible_face(&open, eye, target).unwrap();
        assert!(matches!(face, Face::West | Face::Up));
    }
}
