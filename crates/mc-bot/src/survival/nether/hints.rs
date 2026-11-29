//! Where to look for ruined portals and fortresses, computed from a seed **the user gives**
//! (for example from `/seed` on a server they run). Positions are predictions (docs/SEED.md);
//! the bot must still confirm blocks with its own eyes.

use mc_seed::{Dimension, Structure, StructureHit, Version, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// Ruined portals of the Overworld: partial frames, obsidian and sometimes flint and steel.
    RuinedPortal,
    /// Ruined portals inside the Nether.
    NetherRuinedPortal,
    /// Blaze rods, nether wart.
    Fortress,
    Bastion,
}

impl Goal {
    pub fn structure(self) -> Structure {
        match self {
            Goal::RuinedPortal => Structure::RuinedPortal,
            Goal::NetherRuinedPortal => Structure::NetherRuinedPortal,
            Goal::Fortress => Structure::Fortress,
            Goal::Bastion => Structure::Bastion,
        }
    }
}

/// Up to `count` (at most 16) nearest hits around `from` (x, z in the goal's own dimension).
pub fn hints(version: Version, seed: i64, goal: Goal, from: (i32, i32), radius: i32, count: usize) -> Vec<StructureHit> {
    let kind = goal.structure();
    let dim: Dimension = kind.dimension();
    World::new(version, dim, seed).map_or_else(Vec::new, |mut w| w.nearest_structures(kind, from, radius, count.min(16)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_are_nearest_first_and_bounded() {
        for goal in [Goal::RuinedPortal, Goal::Fortress] {
            let hits = hints(Version::V1_21_1, 12345, goal, (0, 0), 3000, 100);
            assert!(!hits.is_empty() && hits.len() <= 16, "{goal:?}");
            assert!(hits.windows(2).all(|w| w[0].distance <= w[1].distance));
        }
    }
}
