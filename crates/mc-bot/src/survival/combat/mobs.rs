//! The four mobs the bot may fight, their server constants (docs/RE/combat.md) and what is known
//! about one of them. [`Hostile`] is the only thing that can be attacked, and it can only be made
//! from an allowed entity type, so a player can never be a target.

use crate::data::entities as E;
use crate::world::Vec3;

pub const PLAYER_TYPE: i32 = crate::data::entities::PLAYER;
pub const ARROW_TYPE: i32 = crate::data::entities::ARROW;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobKind {
    Zombie,
    Skeleton,
    Creeper,
    Spider,
    /// Any other hostile of `mobdata` (type id inside), fought by its profile.
    Other(i32),
}

impl MobKind {
    /// The allowlist: every other entity type (players above all) is `None`.
    pub fn from_type(type_id: i32) -> Option<MobKind> {
        match type_id {
            E::ZOMBIE => Some(MobKind::Zombie),
            E::SKELETON => Some(MobKind::Skeleton),
            E::CREEPER => Some(MobKind::Creeper),
            E::SPIDER => Some(MobKind::Spider),
            t => super::mobdata::profile(t).map(|_| MobKind::Other(t)),
        }
    }
    /// (width, height) of the collision box.
    pub fn size(self) -> (f64, f64) {
        match self {
            MobKind::Zombie => (0.6, 1.95),
            MobKind::Skeleton => (0.6, 1.99),
            MobKind::Creeper => (0.6, 1.7),
            MobKind::Spider => (1.4, 0.9),
            MobKind::Other(t) => super::mobdata::body(t).0,
        }
    }
    pub fn max_health(self) -> f32 {
        match self {
            MobKind::Spider => 16.0,
            MobKind::Other(t) => super::mobdata::body(t).1,
            _ => 20.0,
        }
    }
    /// Ground speed in blocks per second.
    pub fn speed(self) -> f64 {
        match self {
            MobKind::Zombie => 2.3,
            MobKind::Skeleton | MobKind::Creeper => 2.75,
            MobKind::Spider => 4.0,
            MobKind::Other(t) => super::mobdata::body(t).2,
        }
    }
}

pub const MELEE_GROW: f64 = 0.828;
pub const SWELL_START: f64 = 3.0;
pub const SWELL_CANCEL: f64 = 7.0;
pub const FUSE_TICKS: i32 = 30;
pub const BLAST_RADIUS: f64 = 6.0;
pub const BOW_RANGE: f64 = 15.0;
pub const BOW_DRAW_TICKS: i32 = 20;
pub const SHIELD_WARMUP_TICKS: i32 = 5;

/// A tracked hostile mob.
#[derive(Debug, Clone)]
pub struct Hostile {
    id: i32,
    kind: MobKind,
    pub pos: Vec3,
    pub health: f32,
    /// Creeper: the server says it is swelling.
    pub swelling: bool,
    /// Creeper: estimated fuse progress in ticks.
    pub swell_ticks: i32,
    /// Living entity "using item": a skeleton drawing its bow, for this many ticks.
    pub drawing: bool,
    pub draw_ticks: i32,
    pub aggressive: bool,
    pub baby: bool,
    /// Estimated velocity in blocks per tick (for leading shots).
    pub vel: Vec3,
    /// Slime and magma cube: 1 small, 2 medium, 4 big.
    pub size: i32,
}

impl Hostile {
    pub fn new(id: i32, type_id: i32, pos: Vec3) -> Option<Hostile> {
        let kind = MobKind::from_type(type_id)?;
        let health = kind.max_health();
        Some(Hostile { id, kind, pos, health, swelling: false, swell_ticks: 0, drawing: false, draw_ticks: 0, aggressive: false, baby: false, vel: Vec3::new(0.0, 0.0, 0.0), size: 1 })
    }
    pub fn id(&self) -> i32 {
        self.id
    }
    pub fn kind(&self) -> MobKind {
        self.kind
    }
    fn scale(&self) -> f64 {
        let slime = matches!(self.kind, MobKind::Other(E::SLIME | E::MAGMA_CUBE));
        (if self.baby { 0.5 } else { 1.0 }) * if slime { f64::from(self.size) } else { 1.0 }
    }
    pub fn height(&self) -> f64 {
        self.kind.size().1 * self.scale()
    }
    pub fn half_width(&self) -> f64 {
        self.kind.size().0 / 2.0 * self.scale()
    }
    /// The middle of the upper body.
    pub fn center(&self) -> Vec3 {
        Vec3::new(self.pos.x, self.pos.y + self.height() * 0.6, self.pos.z)
    }
    /// Whether it could hit a player standing at `feet` (melee mobs only).
    pub fn in_melee_of(&self, feet: Vec3, margin: f64) -> bool {
        let reach = match self.kind {
            MobKind::Zombie | MobKind::Spider => MELEE_GROW,
            MobKind::Other(t) => match super::mobdata::profile(t) {
                Some(p) if p.reach > 0.0 => MELEE_GROW + (p.reach - 1.0).max(0.0),
                _ => return false,
            },
            _ => return false,
        };
        let r = self.half_width() + reach + 0.3 + margin;
        (self.pos.x - feet.x).abs() < r && (self.pos.z - feet.z).abs() < r && self.pos.y < feet.y + 1.8 && self.pos.y + self.height() > feet.y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_can_never_become_a_target() {
        let at = Vec3::new(0.0, 0.0, 0.0);
        assert!(Hostile::new(1, PLAYER_TYPE, at).is_none());
        let allowed: Vec<i32> = (0..200).filter(|t| Hostile::new(1, *t, at).is_some()).collect();
        assert!(allowed.contains(&124) && !allowed.contains(&128) && !allowed.contains(&21));
    }

    #[test]
    fn melee_reach_matches_the_server_box() {
        let z = Hostile::new(1, 124, Vec3::new(1.42, 0.0, 0.0)).unwrap();
        assert!(z.in_melee_of(Vec3::new(0.0, 0.0, 0.0), 0.0));
        assert!(!z.in_melee_of(Vec3::new(-0.05, 0.0, 0.0), 0.0));
        let s = Hostile::new(2, 100, Vec3::new(1.8, 0.0, 1.8)).unwrap();
        assert!(s.in_melee_of(Vec3::new(0.0, 0.0, 0.0), 0.0));
    }
}
