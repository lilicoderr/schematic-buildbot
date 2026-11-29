//! Keeping the fight away from friendly players: for every choice of where to run or stand, the
//! ground around a player is closed, unless the bot is already that close (then no closer).

use super::grid::{Grid, Kind};
use crate::world::{BlockPos, Vec3};

pub const PLAYER_BERTH: f64 = 8.0;

pub struct Shun<'a> {
    pub grid: &'a dyn Grid,
    pub feet: Vec3,
    pub players: &'a [Vec3],
}

impl Grid for Shun<'_> {
    fn kind(&self, p: BlockPos) -> Kind {
        let kind = self.grid.kind(p);
        let closed = || {
            self.players.iter().any(|q| {
                let radius = PLAYER_BERTH.min(self.feet.horiz_dist(*q) - 0.75);
                let d = (f64::from(p.x) + 0.5 - q.x).hypot(f64::from(p.z) + 0.5 - q.z);
                d < radius && (f64::from(p.y) - q.y.floor()).abs() <= 2.0
            })
        };
        // water to the route searches: nobody stands there, and sight is not blocked
        if kind == Kind::Air && closed() {
            Kind::Water
        } else {
            kind
        }
    }
}
