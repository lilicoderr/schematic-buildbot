//! Biome and structure finder for a **known** world seed (the one `/seed` prints on
//! a server you administer). It does not crack or extract seeds.
//!
//! Safe wrapper over a vendored copy of cubiomes (MIT). Java Edition, default
//! world type only. Block contents (ores, loot) are not predicted.

mod ffi;
mod search;

pub use search::{BiomeHit, StructureHit};

/// Largest coordinate (blocks) accepted, inside the vanilla world border.
pub const MAX_COORD: i32 = 29_999_000;
/// Largest search radius (blocks).
pub const MAX_RADIUS: i32 = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    V1_20_4,
    V1_21_1,
    V1_21_4,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        match s.trim() {
            "1.20.4" => Some(Version::V1_20_4),
            "1.21.1" | "1.21" => Some(Version::V1_21_1),
            "1.21.4" => Some(Version::V1_21_4),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Version::V1_20_4 => "1.20.4",
            Version::V1_21_1 => "1.21.1",
            Version::V1_21_4 => "1.21.4",
        }
    }

    /// Whether results were compared with a real vanilla server of this version.
    pub fn verified(self) -> bool {
        self == Version::V1_21_1
    }

    fn code(self) -> i32 {
        match self {
            Version::V1_20_4 => 0,
            Version::V1_21_1 => 1,
            Version::V1_21_4 => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Overworld,
    Nether,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Structure {
    Village,
    RuinedPortal,
    NetherRuinedPortal,
    Fortress,
    Bastion,
}

impl Structure {
    pub fn dimension(self) -> Dimension {
        match self {
            Structure::Village | Structure::RuinedPortal => Dimension::Overworld,
            _ => Dimension::Nether,
        }
    }

    fn code(self) -> i32 {
        match self {
            Structure::Village => 0,
            Structure::RuinedPortal => 1,
            Structure::NetherRuinedPortal => 2,
            Structure::Fortress => 3,
            Structure::Bastion => 4,
        }
    }
}

/// One dimension of one seed.
pub struct World {
    handle: ffi::Handle,
    version: Version,
    dimension: Dimension,
}

impl World {
    /// `seed` is the signed number printed by `/seed`. `None` only if memory ran out.
    pub fn new(version: Version, dimension: Dimension, seed: i64) -> Option<World> {
        let dim = match dimension {
            Dimension::Overworld => 0,
            Dimension::Nether => -1,
        };
        let handle = ffi::Handle::new(version.code(), dim, seed as u64)?;
        Some(World { handle, version, dimension })
    }

    pub fn dimension(&self) -> Dimension {
        self.dimension
    }

    /// Biome id at a block position, or `None` outside the accepted range.
    pub fn biome_at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        let inside = x.unsigned_abs() <= MAX_COORD as u32 && z.unsigned_abs() <= MAX_COORD as u32;
        if !inside || !(-64..320).contains(&y) {
            return None;
        }
        let id = self.handle.biome_at_quart(x >> 2, y >> 2, z >> 2);
        (id >= 0).then_some(id)
    }

    pub fn biome_name(&self, id: i32) -> Option<&'static str> {
        biome_name(self.version, id)
    }
}

/// Vanilla id (without `minecraft:`) of a biome number.
pub fn biome_name(version: Version, id: i32) -> Option<&'static str> {
    if !(0..256).contains(&id) {
        return None;
    }
    ffi::biome_name(version.code(), id)
}

pub fn biome_id(version: Version, name: &str) -> Option<i32> {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    (0..256).find(|&id| biome_name(version, id) == Some(name))
}
