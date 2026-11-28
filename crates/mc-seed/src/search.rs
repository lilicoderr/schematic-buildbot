//! Nearest-first searches. All distances are horizontal, in blocks.

use crate::{ffi, Dimension, Structure, World, MAX_COORD, MAX_RADIUS};

/// Height the surface-biome search samples: high above the terrain, where the
/// 1.18+ generator never picks a cave biome.
pub const SURFACE_Y: i32 = 256;
/// Horizontal grid of the biome search (blocks); smaller patches can be missed.
pub const BIOME_STEP: i32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BiomeHit {
    pub x: i32,
    pub z: i32,
    pub id: i32,
    pub distance: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StructureHit {
    pub x: i32,
    pub z: i32,
    pub distance: i32,
}

fn dist(from: (i32, i32), x: i32, z: i32) -> i32 {
    f64::from(x - from.0).hypot(f64::from(z - from.1)).round() as i32
}

fn clamp_from(from: (i32, i32)) -> (i32, i32) {
    let limit = MAX_COORD - MAX_RADIUS;
    (from.0.clamp(-limit, limit), from.1.clamp(-limit, limit))
}

/// Cells on the edge of the square of "radius" `k` around (0, 0).
fn ring(k: i32) -> impl Iterator<Item = (i32, i32)> {
    let top_bottom = (-k..=k).flat_map(move |i| [(i, -k), (i, k)]);
    let sides = (-k + 1..k).flat_map(move |j| [(-k, j), (k, j)]);
    top_bottom.chain(sides).take(if k == 0 { 1 } else { usize::MAX })
}

impl World {
    /// Nearest grid point whose surface biome is one of `ids`, within `radius`.
    pub fn nearest_biome(&self, ids: &[i32], from: (i32, i32), radius: i32) -> Option<BiomeHit> {
        let from = clamp_from(from);
        let radius = radius.clamp(0, MAX_RADIUS);
        let mut best: Option<BiomeHit> = None;
        for k in 0..=radius / BIOME_STEP {
            // every cell of this and later rings is at least k steps away
            if best.is_some_and(|b| b.distance <= k * BIOME_STEP) {
                break;
            }
            for (i, j) in ring(k) {
                let (x, z) = (from.0 + i * BIOME_STEP, from.1 + j * BIOME_STEP);
                let distance = dist(from, x, z);
                if distance > radius || best.is_some_and(|b| b.distance <= distance) {
                    continue;
                }
                match self.biome_at(x, SURFACE_Y, z) {
                    Some(id) if ids.contains(&id) => best = Some(BiomeHit { x, z, id, distance }),
                    _ => {}
                }
            }
        }
        best
    }

    /// Up to `count` nearest structures of one kind within `radius`.
    /// Empty if this world is the wrong dimension for `kind`.
    pub fn nearest_structures(&mut self, kind: Structure, from: (i32, i32), radius: i32, count: usize) -> Vec<StructureHit> {
        let region = ffi::region_chunks(self.version.code(), kind.code()) * 16;
        let mut hits: Vec<StructureHit> = Vec::new();
        if kind.dimension() != self.dimension || region <= 0 || count == 0 {
            return hits;
        }
        let from = clamp_from(from);
        let radius = radius.clamp(0, MAX_RADIUS);
        let home = (from.0.div_euclid(region), from.1.div_euclid(region));
        for k in 0..=radius / region + 1 {
            if hits.len() >= count && hits[count - 1].distance <= (k - 1) * region {
                break;
            }
            for (i, j) in ring(k) {
                if let Some((x, z)) = self.handle.structure_in_region(kind.code(), home.0 + i, home.1 + j) {
                    let distance = dist(from, x, z);
                    if distance <= radius {
                        hits.push(StructureHit { x, z, distance });
                    }
                }
            }
            hits.sort_by_key(|h| (h.distance, h.x, h.z));
        }
        hits.truncate(count);
        hits
    }

    /// Up to `count` nearest of the 128 strongholds (Overworld only).
    pub fn nearest_strongholds(&mut self, from: (i32, i32), count: usize) -> Vec<StructureHit> {
        if self.dimension != Dimension::Overworld {
            return Vec::new();
        }
        let from = clamp_from(from);
        let mut hits: Vec<StructureHit> = self
            .handle
            .strongholds()
            .into_iter()
            .map(|(x, z)| StructureHit { x, z, distance: dist(from, x, z) })
            .collect();
        hits.sort_by_key(|h| (h.distance, h.x, h.z));
        hits.truncate(count);
        hits
    }
}
