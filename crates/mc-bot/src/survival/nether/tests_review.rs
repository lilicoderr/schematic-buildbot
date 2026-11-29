//! Adversarial cases from the safety re-review: what gathering must not take.

use super::frame::{Axis, Frame};
use super::run;
use super::tests_build::Fake;
use super::world::synth::Synth;
use super::world::View;
use crate::world::BlockPos;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

#[test]
fn an_unlit_portal_frame_is_not_mined_for_obsidian() {
    let mut w = Synth::flat("netherrack");
    let f = Frame { origin: p(3, 64, 0), axis: Axis::X, front: 1 };
    let half: Vec<BlockPos> = [(1, 0), (2, 0), (0, 1), (0, 2), (0, 3)].iter().map(|&(u, v)| f.at(u, v, 0)).collect();
    for &b in &half {
        w.set(b, "obsidian");
    }
    let mut body = Fake::new(w, (0, 64, 0), &[("diamond_pickaxe", 1)]);
    assert!(run::gather(&mut body, &["obsidian"], "obsidian", 1).is_err());
    assert!(half.iter().all(|&b| body.block(b) == Some("obsidian")));
}

#[test]
fn a_log_wall_without_a_wild_tree_is_not_gathered() {
    let mut w = Synth::flat("dirt");
    w.fill((3, 3), (64, 66), (-2, 2), "oak_log");
    let mut body = Fake::new(w, (0, 64, 0), &[]);
    assert!(run::gather(&mut body, &["oak_log"], "oak_log", 1).is_err());
    assert!((-2..=2).all(|z| (64..=66).all(|y| body.block(p(3, y, z)) == Some("oak_log"))));
}
