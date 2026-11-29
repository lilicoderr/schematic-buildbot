//! The loaded chunks as a [`Grid`]. Lookups are remembered in a flat window around the bot for
//! the length of one decision, which asks for the same blocks many thousands of times.

use super::grid::{kind_of, Grid, Kind};
use crate::chunks::ChunkStore;
use crate::data::Tables;
use crate::world::{BlockPos, Vec3};
use std::cell::Cell;

const WIDE: i32 = 64;
const TALL: i32 = 48;

pub struct WorldGrid<'a> {
    tables: &'static Tables,
    chunks: &'a ChunkStore,
    corner: (i32, i32, i32),
    seen: Vec<Cell<Option<Kind>>>,
}

impl<'a> WorldGrid<'a> {
    pub fn new(tables: &'static Tables, chunks: &'a ChunkStore, around: Vec3) -> Self {
        let c = (around.x.floor() as i32 - WIDE / 2, around.y.floor() as i32 - TALL / 2, around.z.floor() as i32 - WIDE / 2);
        WorldGrid { tables, chunks, corner: c, seen: vec![Cell::new(None); (WIDE * WIDE * TALL) as usize] }
    }

    fn look_up(&self, p: BlockPos) -> Kind {
        let name = self.chunks.state(p).and_then(|s| self.tables.block_of_state(s));
        name.map_or(Kind::Unknown, kind_of)
    }
}

impl Grid for WorldGrid<'_> {
    fn kind(&self, p: BlockPos) -> Kind {
        let (x, y, z) = (p.x - self.corner.0, p.y - self.corner.1, p.z - self.corner.2);
        if !((0..WIDE).contains(&x) && (0..TALL).contains(&y) && (0..WIDE).contains(&z)) {
            return self.look_up(p);
        }
        let slot = &self.seen[((y * WIDE + z) * WIDE + x) as usize];
        slot.get().unwrap_or_else(|| {
            let k = self.look_up(p);
            slot.set(Some(k));
            k
        })
    }
}
