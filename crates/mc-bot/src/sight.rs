//! Line of sight for breaking: a survival player may only break a block it can see. The planner,
//! the strict simulator and the survival executor all use this one ray test.

use crate::nav::{cell_feet, Cell};
use crate::survival::act::terrain::{face_point, is_hazard, is_passable, visible_face};
use crate::world::{eye_to_box, BlockPos, Face, Vec3, CLICK_REACH, EYE_HEIGHT};

/// Whether a block of this state (`name` or `name[props]`) blocks the view.
pub fn blocks_view(state: &str) -> bool {
    let name = state.split('[').next().unwrap_or(state);
    !is_passable(name) && !is_hazard(name)
}

/// Whether a player standing in cell `from` has a face of `target` in reach and in sight.
pub fn in_sight(solid: &dyn Fn(BlockPos) -> bool, from: Cell, target: BlockPos) -> bool {
    seen_from(solid, cell_feet(from), target)
}

/// [`in_sight`] for a player whose feet are at `feet`.
pub fn seen_from(solid: &dyn Fn(BlockPos) -> bool, feet: Vec3, target: BlockPos) -> bool {
    let eye = Vec3::new(feet.x, feet.y + EYE_HEIGHT, feet.z);
    eye_to_box(feet, target) <= CLICK_REACH && visible_face(solid, eye, target).is_some()
}

/// Whether that one face of `target` can be seen from cell `from` (reach is not looked at).
pub fn face_in_sight(solid: &dyn Fn(BlockPos) -> bool, from: Cell, target: BlockPos, face: Face) -> bool {
    let feet = cell_feet(from);
    face_point(solid, Vec3::new(feet.x, feet.y + EYE_HEIGHT, feet.z), target, face).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_behind_a_wall_is_not_in_sight() {
        let target = BlockPos::new(3, 1, 0);
        let alone = |p: BlockPos| p.y < 0 || p == target;
        assert!(in_sight(&alone, (0, 0, 0), target));
        let walled = |p: BlockPos| alone(p) || (p.x == 2 && (0..4).contains(&p.y) && p.z.abs() < 3);
        assert!(!in_sight(&walled, (0, 0, 0), target));
        assert!(!blocks_view("torch") && !blocks_view("water[level=0]") && blocks_view("oak_stairs[half=top]"));
    }
}
