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

/// How to get back to where the trip started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Return {
    /// Walk to this remembered portal and step in: it leads to the origin.
    Known(Place),
    /// No portal here would lead to the origin: build and light one at `at` (the origin's
    /// coordinates scaled by 1/8 or 8, the height kept), and the server links it to the origin.
    Build { dim: Dim, at: BlockPos },
}

/// The way back to `origin` (a portal the trip entered by) for a bot standing at `here`.
/// A remembered portal counts only if the server would pick the origin from it: the portal's
/// own link leads to within the search square of the origin, not merely nearby.
pub fn return_plan(mem: &PortalMemory, here: Place, origin: Place) -> Option<Return> {
    let (dim, (x, z), _) = exit_search(origin.dim, origin.at)?;
    if here.dim != dim {
        return None;
    }
    let (_, _, half) = exit_search(dim, BlockPos::new(x, origin.at.y, z))?;
    let leads_home = |p: &Portal| {
        p.place.dim == dim
            && match p.leads_to {
                Some(t) => {
                    t.dim == origin.dim
                        && (t.at.x - origin.at.x).abs() <= half
                        && (t.at.z - origin.at.z).abs() <= half
                }
                // never crossed: the server would pick the nearest portal there, maybe the origin
                None => super::portal_link::linked(mem, p.place).is_some_and(|t| same(t, origin)),
            }
    };
    let best = mem
        .portals
        .iter()
        .filter(|p| leads_home(p))
        .min_by_key(|p| {
            let (dx, dz) = (
                i64::from(p.place.at.x - here.at.x),
                i64::from(p.place.at.z - here.at.z),
            );
            dx * dx + dz * dz
        });
    Some(match best {
        Some(p) => Return::Known(p.place),
        None => Return::Build {
            dim,
            at: BlockPos::new(x, origin.at.y, z),
        },
    })
}

#[cfg(test)]
mod return_tests {
    use super::*;

    fn at(dim: Dim, x: i32, z: i32) -> Place {
        Place {
            dim,
            at: BlockPos::new(x, 70, z),
        }
    }

    #[test]
    fn a_nether_portal_is_built_at_an_eighth_of_the_overworld_origin() {
        let origin = at(Dim::Overworld, 805, -402);
        let here = at(Dim::Nether, 130, -40);
        let plan = return_plan(&PortalMemory::default(), here, origin);
        assert_eq!(
            plan,
            Some(Return::Build {
                dim: Dim::Nether,
                at: BlockPos::new(100, 70, -51)
            })
        );
    }

    #[test]
    fn the_portal_the_trip_came_out_of_is_the_way_back() {
        let origin = at(Dim::Overworld, 800, 0);
        let exit = at(Dim::Nether, 100, 0);
        let mut mem = PortalMemory::default();
        mem.crossed(origin, exit);
        assert_eq!(
            return_plan(&mem, at(Dim::Nether, 130, 20), origin),
            Some(Return::Known(exit))
        );
    }

    #[test]
    fn a_portal_that_leads_somewhere_else_is_not_the_way_back() {
        let origin = at(Dim::Overworld, 800, 0);
        let mut mem = PortalMemory::default();
        mem.crossed(at(Dim::Overworld, 2000, 2000), at(Dim::Nether, 250, 250));
        assert!(matches!(
            return_plan(&mem, at(Dim::Nether, 250, 250), origin),
            Some(Return::Build { .. })
        ));
    }

    #[test]
    fn the_plan_only_exists_in_the_dimension_the_exit_lies_in() {
        let origin = at(Dim::Overworld, 800, 0);
        assert_eq!(
            return_plan(&PortalMemory::default(), at(Dim::Overworld, 0, 0), origin),
            None
        );
    }
}
