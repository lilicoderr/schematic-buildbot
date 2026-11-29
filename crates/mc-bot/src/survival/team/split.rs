//! Splitting a build into regions for several builders: layer by layer (y), each layer cut into
//! strips along the longer axis. Every block belongs to exactly one region, so two builders can
//! never place into the same spot, and a region depends on the neighbouring regions of the layer
//! below, so nothing is placed before its support.

use super::board::{TaskBoard, TaskKind};
use super::{Pos, Role, TaskId};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub y: i32,
    pub strip: usize,
    /// Inclusive range along the cut axis.
    pub lo: i32,
    pub hi: i32,
    pub cells: Vec<Pos>,
    /// Indices of regions (in the same result) that must be done first.
    pub deps: Vec<usize>,
}

fn along(p: Pos, use_x: bool) -> i32 {
    if use_x {
        p.0
    } else {
        p.2
    }
}

/// Cut `cells` into regions, at most `parts` strips per layer.
pub fn split(cells: &[Pos], parts: usize) -> Vec<Region> {
    let parts = parts.max(1);
    let (minx, maxx) = cells.iter().fold((i32::MAX, i32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
    let (minz, maxz) = cells.iter().fold((i32::MAX, i32::MIN), |a, p| (a.0.min(p.2), a.1.max(p.2)));
    let use_x = maxx - minx >= maxz - minz;
    let mut layers: BTreeMap<i32, Vec<Pos>> = BTreeMap::new();
    for c in cells {
        layers.entry(c.1).or_default().push(*c);
    }
    let mut out: Vec<Region> = Vec::new();
    let mut prev: Vec<usize> = Vec::new();
    for (y, mut layer) in layers {
        layer.sort_by_key(|p| (along(*p, use_x), p.0, p.2));
        layer.dedup();
        let strips = cut(&layer, parts, use_x);
        let mut now = Vec::new();
        for (i, cs) in strips.into_iter().enumerate() {
            let (lo, hi) = (along(cs[0], use_x), along(cs[cs.len() - 1], use_x));
            let deps = prev.iter().copied().filter(|j| out[*j].hi >= lo - 1 && out[*j].lo <= hi + 1).collect();
            now.push(out.len());
            out.push(Region { y, strip: i, lo, hi, cells: cs, deps });
        }
        prev = now;
    }
    out
}

/// Balanced strips of an already sorted layer; a coordinate is never split across strips.
fn cut(layer: &[Pos], parts: usize, use_x: bool) -> Vec<Vec<Pos>> {
    let total = layer.len();
    let mut strips: Vec<Vec<Pos>> = vec![Vec::new()];
    for (i, p) in layer.iter().enumerate() {
        let cur = strips.len();
        let same_coord = i > 0 && along(layer[i - 1], use_x) == along(*p, use_x);
        let quota = (total * cur).div_ceil(parts);
        if cur < parts && !same_coord && i >= quota && !strips[cur - 1].is_empty() {
            strips.push(Vec::new());
        }
        if let Some(s) = strips.last_mut() {
            s.push(*p);
        }
    }
    strips
}

/// Post one task per region (builder role); dependencies carry over. Returns the task ids.
pub fn post_regions(board: &mut TaskBoard, regions: &[Region], priority: u8) -> Vec<TaskId> {
    let mut ids: Vec<TaskId> = Vec::new();
    for (i, r) in regions.iter().enumerate() {
        let label = format!("build y={} strip {} ({} blocks)", r.y, r.strip, r.cells.len());
        let id = board.post(TaskKind::Build, Role::Builder, priority, r.cells[0], &label);
        if let Some(t) = board.get_mut(id) {
            t.deps = r.deps.iter().map(|d| ids[*d]).collect();
        }
        debug_assert_eq!(ids.len(), i);
        ids.push(id);
    }
    ids
}
