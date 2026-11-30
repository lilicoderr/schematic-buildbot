//! Which portal the server links to (vanilla 1.21.1): going through a portal looks for an
//! existing portal inside a square around the scaled position, 16 blocks in the Nether and
//! 128 in the Overworld, and builds a new one only when none is there. So a known portal that
//! would be picked is reused instead of building a duplicate beside it.

use super::dimension::Dim;
use super::memory::{exit_search, Place, PortalMemory};
use crate::world::BlockPos;

fn d2(a: BlockPos, b: BlockPos) -> i64 {
    let d = |x: i32, y: i32| i64::from(x) - i64::from(y);
    d(a.x, b.x).pow(2) + d(a.y, b.y).pow(2) + d(a.z, b.z).pow(2)
}

/// The known portal the server would pick when `from` is used: the nearest one (then the
/// lowest) inside the search square around the scaled position.
pub fn linked(mem: &PortalMemory, from: Place) -> Option<Place> {
    let (dim, (x, z), half) = exit_search(from.dim, from.at)?;
    let want = BlockPos::new(x, from.at.y, z);
    mem.portals
        .iter()
        .map(|p| p.place)
        .filter(|p| p.dim == dim && (p.at.x - x).abs() <= half && (p.at.z - z).abs() <= half)
        .min_by_key(|p| (d2(p.at, want), p.at.y))
}

/// Where a trip through the portal `from` ends up: the linked portal, or the scaled position
/// where the server builds a new one.
pub fn arrival(mem: &PortalMemory, from: Place) -> Option<Place> {
    linked(mem, from).or_else(|| {
        let (dim, (x, z), _) = exit_search(from.dim, from.at)?;
        Some(Place { dim, at: BlockPos::new(x, from.at.y, z) })
    })
}

/// How to leave a dimension for an Overworld/Nether spot `dest` (where the trip should end).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// Walk to this known portal and step in; it ends within the slack of `dest`.
    Known(Place),
    /// No known portal does: build one at `at` (in `dim`) and the server links it near `dest`.
    Build { dim: Dim, at: BlockPos },
}

fn near(a: BlockPos, b: BlockPos, slack: i32) -> bool {
    (a.x - b.x).abs() <= slack && (a.z - b.z).abs() <= slack
}

/// The portal to step into at `here` (the other dimension than `dest`) to end up near `dest`.
pub fn exit_to(mem: &PortalMemory, here: Place, dest: Place, slack: i32) -> Option<Exit> {
    let (dim, (x, z), _) = exit_search(dest.dim, dest.at)?;
    if here.dim != dim {
        return None;
    }
    let best = mem
        .portals
        .iter()
        .map(|p| p.place)
        .filter(|p| p.dim == dim)
        .filter(|&p| match p.dim_leads(mem) {
            Some(t) => t.dim == dest.dim && near(t.at, dest.at, slack),
            None => false,
        })
        .min_by_key(|p| d2(p.at, here.at));
    Some(match best {
        Some(p) => Exit::Known(p),
        None => Exit::Build { dim, at: BlockPos::new(x, dest.at.y, z) },
    })
}

trait Leads {
    fn dim_leads(self, mem: &PortalMemory) -> Option<Place>;
}

impl Leads for Place {
    /// Where this portal ends: its recorded link, else the server's likely pick.
    fn dim_leads(self, mem: &PortalMemory) -> Option<Place> {
        let known = mem.portals.iter().find(|p| p.place == self).and_then(|p| p.leads_to);
        known.or_else(|| arrival(mem, self))
    }
}

/// Obsidian to carry when setting out: 10 per portal that has to be built.
pub fn obsidian_for(builds: u32) -> i32 {
    10 * builds as i32
}
