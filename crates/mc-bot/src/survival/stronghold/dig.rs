//! Digging into a stronghold from the surface: a staircase down (never straight down), then a
//! level tunnel to the first stronghold block. Every step is judged before a block is broken:
//! fluids, gravity blocks, infested blocks and unknown chunks stop it, and the caller turns.

use crate::survival::nether::world::{is_fluid, is_gravity, View};
use crate::world::BlockPos;

/// Lowest feet level the staircase goes to.
pub const MIN_Y: i32 = -40;
/// Most steps of one descent.
pub const MAX_STEPS: u32 = 160;

pub type Dir = (i32, i32);
pub const DIRS: [Dir; 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Break these (solid ones among the cells of the step), top first, then walk in.
    Clear(Vec<BlockPos>),
    Hazard(&'static str),
}

/// Blocks that are never dug: unbreakable, or ones that wake silverfish or guard the portal.
pub fn never_dug(name: &str) -> Option<&'static str> {
    if name.starts_with("infested_") {
        return Some("infested block (silverfish)");
    }
    match name {
        "bedrock" | "barrier" | "reinforced_deepslate" | "end_portal_frame" | "end_portal" => Some("unbreakable"),
        "spawner" => Some("spawner"),
        "chest" | "trapped_chest" => Some("chest"),
        _ => None,
    }
}

fn is_air(name: &str) -> bool {
    matches!(name, "air" | "cave_air" | "void_air")
}

/// Whether the step from `feet` one column on in direction `dir`, down by `drop` (0 or 1), is
/// safe to dig, and which cells it needs broken. The landing cell and the one above it, and
/// for a drop also the cell at the old head height, must be open afterwards; the floor under
/// the landing must hold.
pub fn check_step(v: &dyn View, feet: BlockPos, dir: Dir, drop: i32) -> Verdict {
    let (x, z) = (feet.x + dir.0, feet.z + dir.1);
    let landing = feet.y - drop;
    if landing < MIN_Y {
        return Verdict::Hazard("too deep");
    }
    let mut dig = Vec::new();
    // the column itself from the top down, plus the cell above the head (gravity, fluids)
    for y in (landing..=feet.y + 1).rev() {
        let p = BlockPos::new(x, y, z);
        let Some(name) = v.block(p) else { return Verdict::Hazard("chunk not loaded") };
        if is_fluid(name) {
            return Verdict::Hazard("fluid in the way");
        }
        if let Some(why) = never_dug(name) {
            return Verdict::Hazard(why);
        }
        if !is_air(name) && !crate::survival::act::terrain::is_passable(name) {
            dig.push(p);
        }
    }
    let above = BlockPos::new(x, feet.y + 2, z);
    match v.block(above) {
        None => return Verdict::Hazard("chunk not loaded"),
        Some(n) if is_fluid(n) || is_gravity(n) => return Verdict::Hazard("falling or flowing block above"),
        _ => {}
    }
    // fluids behind the walls would flood the tunnel once the wall is gone
    for y in landing..=feet.y + 1 {
        for (dx, dz) in DIRS {
            let side = BlockPos::new(x + dx, y, z + dz);
            match v.block(side) {
                None => return Verdict::Hazard("chunk not loaded"),
                Some(n) if is_fluid(n) => return Verdict::Hazard("fluid beside the way"),
                _ => {}
            }
        }
    }
    let floor = BlockPos::new(x, landing - 1, z);
    match v.block(floor) {
        None => Verdict::Hazard("chunk not loaded"),
        Some(n) if is_fluid(n) => Verdict::Hazard("fluid below"),
        Some(n) if is_air(n) || crate::survival::act::terrain::is_passable(n) => Verdict::Hazard("no floor"),
        Some(n) if n == "bedrock" => Verdict::Hazard("bedrock below"),
        Some(_) => Verdict::Clear(dig),
    }
}

/// The first direction that works, `preferred` first, then a quarter turn each way, then back.
pub fn pick_dir(v: &dyn View, feet: BlockPos, preferred: Dir, drop: i32) -> Option<(Dir, Vec<BlockPos>)> {
    let i = DIRS.iter().position(|&d| d == preferred).unwrap_or(0);
    [0, 1, 3, 2].into_iter().map(|k| DIRS[(i + k) % 4]).find_map(|d| match check_step(v, feet, d, drop) {
        Verdict::Clear(cells) => Some((d, cells)),
        Verdict::Hazard(_) => None,
    })
}

/// Names that only stronghold masonry is made of (in the stone of the world around it).
pub fn is_stronghold_block(name: &str) -> bool {
    matches!(
        name,
        "stone_bricks" | "mossy_stone_bricks" | "cracked_stone_bricks" | "chiseled_stone_bricks" | "stone_brick_stairs" | "stone_brick_slab" | "iron_bars" | "end_portal_frame"
    ) || name.starts_with("infested_") && name.ends_with("stone_bricks")
}

/// The direction (one of four) that points most nearly from `from` toward `to`.
pub fn dir_toward(from: BlockPos, to: BlockPos) -> Dir {
    let (dx, dz) = (to.x - from.x, to.z - from.z);
    if dx.abs() >= dz.abs() {
        (dx.signum(), 0)
    } else {
        (0, dz.signum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::nether::world::synth::Synth;

    fn stone() -> Synth {
        Synth { floor_y: 200, ground: "stone", edits: Default::default() }
    }

    #[test]
    fn a_stair_step_breaks_three_cells_of_its_column() {
        let w = stone();
        let Verdict::Clear(cells) = check_step(&w, BlockPos::new(0, 60, 0), (1, 0), 1) else { panic!() };
        assert_eq!(cells, vec![BlockPos::new(1, 61, 0), BlockPos::new(1, 60, 0), BlockPos::new(1, 59, 0)]);
    }

    #[test]
    fn open_cells_are_not_dug() {
        let mut w = stone();
        w.set(BlockPos::new(1, 61, 0), "air");
        w.set(BlockPos::new(1, 60, 0), "air");
        let Verdict::Clear(cells) = check_step(&w, BlockPos::new(0, 60, 0), (1, 0), 0) else { panic!() };
        assert!(cells.is_empty());
    }

    #[test]
    fn water_lava_and_gravel_stop_the_step() {
        for (name, at) in [("water", (1, 60, 0)), ("lava", (1, 58, 0)), ("gravel", (1, 62, 0)), ("lava", (2, 60, 0)), ("lava", (1, 58, 0))] {
            let mut w = stone();
            w.set(BlockPos::new(at.0, at.1, at.2), name);
            assert!(matches!(check_step(&w, BlockPos::new(0, 60, 0), (1, 0), 1), Verdict::Hazard(_)), "{name} at {at:?}");
        }
    }

    #[test]
    fn infested_blocks_are_never_dug_and_the_bot_turns() {
        let mut w = stone();
        w.set(BlockPos::new(1, 60, 0), "infested_stone_bricks");
        assert_eq!(check_step(&w, BlockPos::new(0, 60, 0), (1, 0), 1), Verdict::Hazard("infested block (silverfish)"));
        let (d, _) = pick_dir(&w, BlockPos::new(0, 60, 0), (1, 0), 1).unwrap();
        assert_eq!(d, (0, 1));
    }

    #[test]
    fn no_floor_unloaded_and_depth_limit() {
        let mut w = stone();
        w.set(BlockPos::new(1, 58, 0), "air");
        assert_eq!(check_step(&w, BlockPos::new(0, 60, 0), (1, 0), 1), Verdict::Hazard("no floor"));
        assert_eq!(check_step(&stone(), BlockPos::new(0, MIN_Y, 0), (1, 0), 1), Verdict::Hazard("too deep"));
    }

    #[test]
    fn the_stair_never_digs_straight_down() {
        let w = stone();
        let mut at = BlockPos::new(0, 60, 0);
        for _ in 0..5 {
            let Verdict::Clear(_) = check_step(&w, at, (1, 0), 1) else { panic!() };
            at = BlockPos::new(at.x + 1, at.y - 1, at.z);
        }
        assert_eq!((at.x, at.y), (5, 55));
    }

    #[test]
    fn stronghold_masonry_and_heading() {
        assert!(is_stronghold_block("mossy_stone_bricks") && !is_stronghold_block("stone"));
        assert!(is_stronghold_block("infested_cracked_stone_bricks"));
        assert_eq!(dir_toward(BlockPos::new(0, 0, 0), BlockPos::new(3, 0, -9)), (0, -1));
    }
}
