use super::*;
use crate::multi::{est_seconds, joint, partition, placed_by, MultiPlan};
use crate::schematic::Schematic;
use crate::world::BlockPos;
use std::collections::HashSet;

const ORIGIN: (i32, i32, i32) = (2, 65, 2);

fn slab(len: usize, depth: usize) -> Schematic {
    let row = "S".repeat(len);
    let layer = vec![row; depth].join("\n");
    Schematic::parse(&format!("palette S stone\nlayer 0\n{layer}\nlayer 1\n{layer}\n")).unwrap()
}

fn plan(schem: &Schematic, bots: usize) -> MultiPlan {
    partition::partition(schem, ORIGIN, 767, bots, &mut |_| {}).unwrap()
}

fn done_at(multi: &MultiPlan, fractions: &[f64]) -> Vec<Vec<usize>> {
    vec![multi.phases[0].iter().map(|p| (p.plan.steps.len() as f64 * fractions[p.bot]) as usize).collect()]
}

#[test]
fn a_dropped_bots_rest_is_resplit_among_the_others_and_stays_exact() {
    let _bound = crate::watchdog::watchdog(300);
    let schem = slab(18, 4);
    let multi = plan(&schem, 3);
    let done = done_at(&multi, &[0.5, 0.3, 0.6]);
    let standing = standing_after(&multi, &done);
    assert!(!standing.is_empty() && standing.len() < schem.blocks.len());
    let fixed = resplit(&schem, ORIGIN, 767, &standing, &[0, 2], &mut |_| {}).unwrap();
    assert_eq!(fixed.survivors, vec![0, 2]);
    assert_eq!(fixed.multi.bots, 2);
    joint::check_from(&fixed.multi, &schem, ORIGIN, &standing).unwrap();
    let have: HashSet<BlockPos> = standing.iter().map(|s| s.0).collect();
    let again: Vec<BlockPos> = fixed.multi.phases.iter().flatten().flat_map(|p| placed_by(&p.plan)).map(|b| b.0).collect();
    assert_eq!(again.len() + have.len(), schem.blocks.len(), "every block exactly once");
    assert!(again.iter().all(|p| !have.contains(p)), "nothing already standing is placed again");
}

#[test]
fn the_last_bot_alone_finishes_the_build() {
    let _bound = crate::watchdog::watchdog(300);
    let schem = slab(12, 3);
    let multi = plan(&schem, 2);
    let standing = standing_after(&multi, &done_at(&multi, &[0.4, 0.4]));
    let fixed = resplit(&schem, ORIGIN, 767, &standing, &[1], &mut |_| {}).unwrap();
    assert_eq!((fixed.multi.bots, fixed.survivors.clone()), (1, vec![1]));
    joint::check_from(&fixed.multi, &schem, ORIGIN, &standing).unwrap();
}

#[test]
fn a_finished_build_needs_no_repair_and_a_wrong_block_is_refused() {
    let schem = slab(12, 3);
    let multi = plan(&schem, 2);
    let full = standing_after(&multi, &done_at(&multi, &[1.0, 1.0]));
    let fixed = resplit(&schem, ORIGIN, 767, &full, &[0], &mut |_| {}).unwrap();
    assert!(fixed.multi.phases.is_empty());
    let mut wrong = full;
    wrong[0].1 = "minecraft:dirt".into();
    assert!(resplit(&schem, ORIGIN, 767, &wrong, &[0, 1], &mut |_| {}).is_err());
    assert!(resplit(&schem, ORIGIN, 767, &[], &[], &mut |_| {}).is_err(), "no survivor, no plan");
}

#[test]
fn the_joint_check_still_rejects_a_repair_that_overlaps_standing_blocks() {
    let schem = slab(12, 3);
    let multi = plan(&schem, 2);
    let standing = standing_after(&multi, &done_at(&multi, &[0.5, 0.5]));
    // the unrepaired plan replays the same blocks again on top of the standing ones
    assert!(joint::check_from(&multi, &schem, ORIGIN, &standing).is_err());
}

#[test]
fn more_bots_finish_sooner_in_the_simulated_estimate() {
    let _bound = crate::watchdog::watchdog(600);
    let schem = slab(24, 6);
    let single = crate::slice::slice(&schem, ORIGIN, 767).unwrap();
    let one = est_seconds(&single);
    let mut last = one;
    for bots in [2, 3, 4] {
        let multi = plan(&schem, bots);
        joint::check(&multi, &schem, ORIGIN).unwrap();
        let t = multi.est_seconds();
        println!("SPEEDUP bots={bots} est={t:.0}s single={one:.0}s x{:.2}", one / t);
        assert!(t < one, "{bots} bots must beat one bot");
        last = last.min(t);
    }
    assert!(last < one * 0.7, "the best layout is at least 1.4x faster");
}
