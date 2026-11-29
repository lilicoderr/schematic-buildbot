//! What the simulated world does to the bot besides mobs: falls, lava and slow healing, plus
//! the seeded randomness of the sweeps. Values read from the 1.21.1 server (docs/RE/combat.md).

use super::grid::{Grid, Kind};
use crate::world::{BlockPos, Vec3};

/// xorshift64*: the same seed always gives the same fight.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    /// In [0, 1).
    pub fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }
}

#[derive(Debug, Default)]
pub struct Exposure {
    /// Highest point since the bot last stood on something.
    apex: Option<f64>,
    burning: u32,
    clock: u32,
    /// Times the body entered lava or water (knockback included).
    pub lava_entries: u32,
    pub water_entries: u32,
    pub in_lava: bool,
    in_water: bool,
    pub fall_damage: f64,
}

impl Exposure {
    /// One tick at `feet`; returns the damage taken. `fed` allows natural healing.
    pub fn tick(&mut self, grid: &dyn Grid, feet: Vec3, on_ground: bool, health: &mut f64, fed: bool) {
        self.clock += 1;
        let cell = BlockPos::new(feet.x.floor() as i32, (feet.y + 0.01).floor() as i32, feet.z.floor() as i32);
        let here = grid.kind(cell);
        let (lava, water) = (here == Kind::Hazard, here == Kind::Water);
        self.lava_entries += u32::from(lava && !self.in_lava);
        self.water_entries += u32::from(water && !self.in_water);
        (self.in_lava, self.in_water) = (lava, water);
        if water {
            // water breaks a fall and puts the fire out
            (self.apex, self.burning) = (None, 0);
        } else if on_ground {
            let fall = self.apex.take().map_or(0.0, |a| (a - feet.y - 3.0 - 1e-6).ceil().max(0.0));
            self.fall_damage += fall;
            *health -= fall;
        } else {
            self.apex = Some(self.apex.map_or(feet.y, |a| a.max(feet.y)));
        }
        if lava {
            self.burning = 300;
            // 4 per hit, and a hit protects for half a second
            if self.clock.is_multiple_of(10) {
                *health -= 4.0;
            }
        } else if self.burning > 0 {
            self.burning -= 1;
            if self.burning.is_multiple_of(20) {
                *health -= 1.0;
            }
        }
        // the slow natural healing of a fed player; the fast one needs saturation
        if fed && *health > 0.0 && self.clock.is_multiple_of(80) {
            *health = (*health + 1.0).min(20.0);
        }
    }
}
