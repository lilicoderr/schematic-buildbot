//! The executor loop: one [`Fight`] decision per game tick over a body that can see the End and
//! act at tick level. `survival::dragon::kill_dragon` runs it on bodies that offer one.

use super::bedstrike::BedStrike;
use super::fight::{Exit, Fight};
use super::{Cloud, Crystal, DragonSeen, EndAct, Obs};
use crate::survival::combat::grid::Grid;
use crate::survival::combat::projectile::Projectile;
use crate::survival::run::{Fail, Outcome};
use crate::world::Vec3;

/// What the body sees this tick (owned; the grid is borrowed separately).
#[derive(Debug, Clone)]
pub struct Snap {
    pub feet: Vec3,
    pub health: f32,
    pub blocks: i32,
    pub arrows: i32,
    pub has_bow: bool,
    pub drawn: i32,
    pub crystals: Vec<Crystal>,
    pub dragon: Option<DragonSeen>,
    pub enders: Vec<Vec3>,
    pub clouds: Vec<Cloud>,
    pub projectiles: Vec<Projectile>,
    pub vel_y: f64,
    pub on_ground: bool,
    pub helmet: bool,
    pub phase: Option<super::dragon::Phase>,
    pub portal: Option<Vec3>,
    /// The bot stands in the exit portal (it has left, or is about to).
    pub exited: bool,
    /// The weapon in hand is charged for a full hit.
    pub charged: bool,
    /// The dragon fight is over (dragon dead and the exit portal active).
    pub dragon_dead: bool,
    /// Beds in the pack (any colour).
    pub beds: i32,
    /// Armour points and toughness worn (0, 0 when unknown: the strike then reckons the worst).
    pub armor: (f64, f64),
}

/// A body with tick-level control in the End.
pub trait EndBody {
    fn grid(&self) -> Box<dyn Grid + '_>;
    fn snap(&self) -> Snap;
    /// Carry out the act for this tick (packets: look, use item, swing, place, dig, move).
    fn act(&mut self, a: &EndAct) -> Result<(), Fail>;
    /// Let one game tick pass.
    fn tick(&mut self) -> Result<(), Fail>;
}

/// Longest fight before giving up (one hour of ticks).
pub const MAX_TICKS: u32 = 72_000;

/// Run the fight until the dragon is dead, the bot dies or the time is up.
pub fn drive(body: &mut dyn EndBody, exit: Exit, max_ticks: u32) -> Outcome {
    drive_with(body, exit, max_ticks, false)
}

/// [`drive`], with the bed strike on the perched dragon when `bed_strike` (it falls back to the
/// sword and the bow whenever its safety rules say so).
pub fn drive_with(body: &mut dyn EndBody, exit: Exit, max_ticks: u32, bed_strike: bool) -> Outcome {
    let mut fight = Fight::new(exit);
    let mut bed = bed_strike.then(BedStrike::default);
    for _ in 0..max_ticks {
        let s = body.snap();
        if s.dragon_dead && (exit == Exit::Stay || s.exited) {
            return Outcome::Done;
        }
        let act = {
            let grid = body.grid();
            let o = Obs {
                grid: &*grid,
                feet: s.feet,
                health: s.health,
                blocks: s.blocks,
                arrows: s.arrows,
                has_bow: s.has_bow,
                drawn: s.drawn,
                crystals: &s.crystals,
                dragon: s.dragon,
                enders: &s.enders,
                clouds: &s.clouds,
                projectiles: &s.projectiles,
                vel_y: s.vel_y,
                on_ground: s.on_ground,
                helmet: s.helmet,
                phase: s.phase,
                portal: s.portal,
            };
            bed.as_mut().and_then(|b| b.step(&o, s.beds, s.armor)).unwrap_or_else(|| fight.step(&o, s.charged))
        };
        let res = body.act(&act).and_then(|()| body.tick());
        match res {
            Ok(()) => {}
            Err(Fail::Lost(w)) => return Outcome::Interrupted(w),
            Err(Fail::Died) => return Outcome::Stuck("died in the End".into()),
            Err(Fail::Soft(_)) => {}
        }
    }
    Outcome::Stuck("the dragon fight ran out of time".into())
}

impl<G: Grid + ?Sized> Grid for &G {
    fn kind(&self, p: crate::world::BlockPos) -> crate::survival::combat::grid::Kind {
        (**self).kind(p)
    }
}
