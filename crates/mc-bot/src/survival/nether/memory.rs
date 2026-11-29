//! Remembered portals and which one leads to which, kept in a small text file.
//! One line per portal: `dim x y z [dim x y z]` (the second group is where it led).

use super::dimension::Dim;
use crate::world::BlockPos;
use std::io;
use std::path::Path;

pub const MAX_PORTALS: usize = 64;
/// Portal blocks closer than this belong to the same portal.
const SAME: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub dim: Dim,
    pub at: BlockPos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Portal {
    pub place: Place,
    pub leads_to: Option<Place>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PortalMemory {
    pub portals: Vec<Portal>,
}

fn same(a: Place, b: Place) -> bool {
    let d = (a.at.x - b.at.x).abs().max((a.at.y - b.at.y).abs()).max((a.at.z - b.at.z).abs());
    a.dim == b.dim && d <= SAME
}

impl PortalMemory {
    /// Add or update the portal at `place`; a known destination is never forgotten.
    pub fn remember(&mut self, place: Place, leads_to: Option<Place>) {
        if let Some(p) = self.portals.iter_mut().find(|p| same(p.place, place)) {
            p.leads_to = leads_to.or(p.leads_to);
            return;
        }
        if self.portals.len() >= MAX_PORTALS {
            self.portals.remove(0);
        }
        self.portals.push(Portal { place, leads_to });
    }

    /// A crossing links both ends. The way back is an expectation: the server picks the exit
    /// by distance, which need not be the portal that was used to come.
    pub fn crossed(&mut self, entry: Place, exit: Place) {
        self.remember(entry, Some(exit));
        self.remember(exit, Some(entry));
    }

    /// The nearest remembered portal of `dim`.
    pub fn nearest(&self, dim: Dim, from: BlockPos) -> Option<Portal> {
        let d = |p: &Portal| {
            let (x, z) = (i64::from(p.place.at.x - from.x), i64::from(p.place.at.z - from.z));
            x * x + z * z
        };
        self.portals.iter().filter(|p| p.place.dim == dim).min_by_key(|p| d(p)).copied()
    }

    pub fn to_text(&self) -> String {
        let one = |p: Place| format!("{} {} {} {}", p.dim.name(), p.at.x, p.at.y, p.at.z);
        let line = |p: &Portal| match p.leads_to {
            Some(t) => format!("{} {}\n", one(p.place), one(t)),
            None => format!("{}\n", one(p.place)),
        };
        self.portals.iter().map(line).collect()
    }

    /// Unreadable lines are skipped.
    pub fn from_text(text: &str) -> Self {
        let place = |w: &[&str]| -> Option<Place> {
            let at = BlockPos::new(w[1].parse().ok()?, w[2].parse().ok()?, w[3].parse().ok()?);
            Some(Place { dim: Dim::parse(w[0])?, at })
        };
        let mut out = PortalMemory::default();
        for line in text.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            if w.len() != 4 && w.len() != 8 {
                continue;
            }
            if let Some(p) = place(&w[..4]) {
                out.remember(p, if w.len() == 8 { place(&w[4..]) } else { None });
            }
        }
        out
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(Self::from_text(&text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        std::fs::write(path, self.to_text())
    }
}

/// Where the server looks for an exit portal: the horizontally scaled position and the half
/// width of the square it searches there (it builds a new portal if none is inside).
pub fn exit_search(from: Dim, at: BlockPos) -> Option<(Dim, (i32, i32), i32)> {
    match from {
        Dim::Overworld => Some((Dim::Nether, (at.x.div_euclid(8), at.z.div_euclid(8)), 16)),
        Dim::Nether => Some((Dim::Overworld, (at.x.saturating_mul(8), at.z.saturating_mul(8)), 128)),
        _ => None,
    }
}
