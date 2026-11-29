//! After a death: come back to life, try to fetch the things, carry on with a new plan.

use super::body::{Body, Fail, Res};
use super::ctx::Run;
use super::death::{decide, drops_lost, Facts, Verdict, DESPAWN_SECS};
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl<B: Body> Run<B> {
    pub fn recover(&mut self) -> Res<()> {
        let died_at = self.body.feet();
        self.say(format!("died at {died_at:?}"));
        self.state.death = Some(died_at);
        self.state.death_at = Some(now());
        self.state.save();
        self.body.respawn()?;
        self.recover_drops()
    }

    fn forget_death(&mut self) {
        self.state.death = None;
        self.state.death_at = None;
        self.state.save();
    }

    /// Fetch what lies at the remembered death place (dropped items last five minutes), unless
    /// that is hopeless or too dangerous; the plan is made again from what is carried either way.
    pub fn recover_drops(&mut self) -> Res<()> {
        let Some(at) = self.state.death else { return Ok(()) };
        // a record without a time is from before the timer: treat it as fresh
        let age = self.state.death_at.map_or(0, |t| now().saturating_sub(t));
        let lost = drops_lost(&|p| self.body.block(p), at);
        let feet = self.body.feet();
        let d = |a: i32, b: i32| f64::from(a - b);
        let facts = Facts {
            age,
            distance: (d(at.0, feet.0).powi(2) + d(at.2, feet.2).powi(2)).sqrt(),
            night: self.body.is_night(),
            health: self.body.health(),
            hostiles_near: self.body.hostiles_near(at, 16.0),
            armed: super::gear_pick::best_sword(&self.body.carried()).is_some(),
        };
        if let Some(why) = lost {
            self.say(format!("{why}: gathering again"));
        } else if let Verdict::GiveUp(why) = decide(&facts) {
            self.say(format!("not going back: {why}"));
        } else if age < DESPAWN_SECS {
            let _ = self.body.wear_best();
            let walked = self.travel_to(at.0, at.2, 3).and_then(|()| self.body.collect(&[], 8.0));
            match walked {
                Ok(()) => self.say("back at the death place"),
                Err(Fail::Soft(why)) => self.say(format!("could not get the dropped things: {why}")),
                Err(e) => return Err(e),
            }
        }
        let _ = self.body.wear_best();
        self.forget_death();
        Ok(())
    }
}
