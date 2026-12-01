//! The Ender Dragon fight (1.21.1): crystals, dragon, breath, endermen and the void. Pure
//! decision logic over a [`Grid`]; the executor turns an [`EndAct`] into packets.
//! Rules behind the constants: docs/RE/end.md. **Not live-tested.**

pub mod bedstrike;
pub mod breath;
pub mod cage;
pub mod crystals;
pub mod driver;
pub mod dragon;
pub mod endermen;
pub mod fight;
pub mod sim_end;
pub mod route;
pub mod void;
pub mod world;

#[cfg(test)]
mod tests_end;
#[cfg(test)]
mod tests_fight;

use crate::world::{BlockPos, Vec3};

/// An end crystal as tracked from entity packets (`pos` is the entity position, the crystal's
/// centre; it floats one block above its bedrock base).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crystal {
    pub id: i32,
    pub pos: Vec3,
    /// Surrounded by iron bars (the two caged pillars).
    pub caged: bool,
}

/// The dragon as seen: body centre, velocity per tick and the head part's centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DragonSeen {
    pub pos: Vec3,
    pub vel: Vec3,
    pub head: Vec3,
}

/// A lingering dragon-breath cloud (area_effect_cloud entity).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cloud {
    pub pos: Vec3,
    pub radius: f64,
}

/// What the executor does this tick.
#[derive(Debug, Clone, PartialEq)]
pub enum EndAct {
    /// Aim with the bow; keep drawing or release.
    Shoot { yaw: f32, pitch: f32, release: bool },
    /// Walk toward `to` (block centre), looking where it goes.
    Walk { to: Vec3 },
    /// Jump and put a block at `place` (pillaring up beside a tower).
    Rise { place: BlockPos },
    /// Place a block at `at` (void guard, enderman or breath cover).
    Place { at: BlockPos },
    /// Dig the block `at` (iron bars).
    Break { at: BlockPos },
    /// Swing at the point `aim`.
    Strike { aim: Vec3, critical: bool },
    /// Look at `face` and stand (never at an enderman's face).
    Hold { face: Vec3 },
    /// Raise the shield toward `face`.
    Shield { face: Vec3 },
    /// Jump (to come down on the target for a critical hit).
    Jump,
    /// Lay a bed on the block `at` (its foot cell) from where the bot stands.
    PlaceBed { at: BlockPos },
    /// Click the bed at `at`: in the End it explodes.
    UseBed { at: BlockPos },
    /// No ground path to `goal` (a gap in the void): bridge it (`moves::gap::plan`, void-safe).
    Cross { goal: Vec3 },
    /// Nothing to do.
    Idle,
}

/// Everything one decision sees.
pub struct Obs<'a> {
    pub grid: &'a dyn crate::survival::combat::grid::Grid,
    pub feet: Vec3,
    pub health: f32,
    /// Placeable blocks in the inventory.
    pub blocks: i32,
    pub arrows: i32,
    pub has_bow: bool,
    /// Ticks the bow has been drawn (0: not drawing).
    pub drawn: i32,
    pub crystals: &'a [Crystal],
    pub dragon: Option<DragonSeen>,
    /// Enderman feet positions.
    pub enders: &'a [Vec3],
    pub clouds: &'a [Cloud],
    pub projectiles: &'a [crate::survival::combat::projectile::Projectile],
    pub vel_y: f64,
    pub on_ground: bool,
    /// The phase the server reported (entity data), if it did.
    pub phase: Option<dragon::Phase>,
    /// The nearest exit portal cell (centre), once it exists.
    pub portal: Option<Vec3>,
    /// A carved pumpkin is on the head.
    pub helmet: bool,
    /// The dragon's death was seen (the fight is over; see `EndWorld::dragon_dead`).
    pub dragon_dead: bool,
}

impl Crystal {
    /// The middle of the 2x2x2 hit box (the entity position is its base).
    pub fn centre(&self) -> Vec3 {
        Vec3::new(self.pos.x, self.pos.y + 1.0, self.pos.z)
    }
}
