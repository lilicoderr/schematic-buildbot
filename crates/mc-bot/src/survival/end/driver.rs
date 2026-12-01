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
    /// The dragon's death was seen (the fight is over once the bot may leave; see `EndWorld`).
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

/// The outcome text when the bot dies in the End: nothing is sent while dead, and the respawn
/// point is the overworld bed or spawn, so the run has to re-enter through the stronghold portal.
pub const DIED_IN_END: &str = "died in the End (respawns in the overworld; re-enter through the stronghold portal)";

/// A progress line on stderr at least this often while the fight runs.
pub const PROGRESS_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// Longest fight before giving up (one hour of ticks).
pub const MAX_TICKS: u32 = 72_000;

/// Run the fight until the dragon is dead, the bot dies or the time is up.
pub fn drive(body: &mut dyn EndBody, exit: Exit, max_ticks: u32) -> Outcome {
    drive_with(body, exit, max_ticks, false)
}

/// [`drive`], with the bed strike on the perched dragon when `bed_strike` (it falls back to the
/// sword and the bow whenever its safety rules say so).
pub fn drive_with(body: &mut dyn EndBody, exit: Exit, max_ticks: u32, bed_strike: bool) -> Outcome {
    let mut fight = Fight::new(exit).approaching(Vec3::new(super::dragon::FOUNTAIN.0, 64.0, super::dragon::FOUNTAIN.1));
    let mut bed = bed_strike.then(BedStrike::default);
    let mut last_progress = std::time::Instant::now();
    for _ in 0..max_ticks {
        let s = body.snap();
        if last_progress.elapsed() >= PROGRESS_EVERY {
            last_progress = std::time::Instant::now();
            let dragon = s.dragon.map_or("unseen".to_string(), |d| format!("at {:.0} {:.0} {:.0}", d.pos.x, d.pos.y, d.pos.z));
            eprintln!(
                "end: progress feet {:.1} {:.1} {:.1} hp {:.1} blocks {} arrows {} crystals {} dragon {}",
                s.feet.x, s.feet.y, s.feet.z, s.health, s.blocks, s.arrows, s.crystals.len(), dragon
            );
        }
        if s.dragon_dead && (exit == Exit::Stay || s.exited) {
            return Outcome::Done;
        }
        if s.health <= 0.0 {
            return Outcome::Stuck(DIED_IN_END.into());
        }
        if super::fight::no_ammo(&s.crystals, s.has_bow, s.arrows) {
            return Outcome::Stuck(super::fight::NO_ARROWS.into());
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
                dragon_dead: s.dragon_dead,
            };
            bed.as_mut().and_then(|b| b.step(&o, s.beds, s.armor)).unwrap_or_else(|| fight.step(&o, s.charged))
        };
        let res = body.act(&act).and_then(|()| body.tick());
        match res {
            Ok(()) => {}
            Err(Fail::Lost(w)) => return Outcome::Interrupted(w),
            Err(Fail::Died) => return Outcome::Stuck(DIED_IN_END.into()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::end::sim_end::Sim;

    /// A dead body: any act is a bug.
    struct Dead(Sim, u32);
    impl EndBody for Dead {
        fn grid(&self) -> Box<dyn Grid + '_> {
            self.0.grid()
        }
        fn snap(&self) -> Snap {
            let mut s = self.0.snap();
            s.health = 0.0;
            s
        }
        fn act(&mut self, _: &EndAct) -> Result<(), Fail> {
            self.1 += 1;
            Ok(())
        }
        fn tick(&mut self) -> Result<(), Fail> {
            Ok(())
        }
    }

    #[test]
    fn a_dead_bot_sends_nothing_and_reports_the_death() {
        let mut d = Dead(Sim::new(), 0);
        assert_eq!(drive(&mut d, Exit::Stay, 100), Outcome::Stuck(DIED_IN_END.into()));
        assert_eq!(d.1, 0);
    }
}
