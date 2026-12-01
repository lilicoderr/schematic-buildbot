//! After a death: come back to life, try to fetch the things, carry on with a new plan.

use super::body::{Body, Fail, Res};
use super::ctx::Run;
use super::death::{decide, drops_lost, Facts, Verdict, DESPAWN_SECS};
use crate::nav::Cell;
use crate::survival::nether::dimension::Dim;
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl<B: Body> Run<B> {
    pub fn recover(&mut self) -> Res<()> {
        let died_at = self.body.feet();
        // before the respawn: the body still stands where it died
        let died_in = self.body.dimension();
        self.say(format!("died at {died_at:?}"));
        self.lost_items = super::care_run::held(&self.body.carried());
        self.state.death = Some(died_at);
        self.state.death_dim = died_in;
        self.state.death_at = Some(now());
        self.state.save();
        self.body.respawn()?;
        match self.mind_night() {
            Ok(()) | Err(Fail::Soft(_)) => {}
            Err(e) => return Err(e),
        }
        self.recover_drops()
    }

    fn forget_death(&mut self) {
        self.state.death = None;
        self.state.death_at = None;
        self.state.death_dim = None;
        self.state.save();
    }

    /// Step back into `dim` through the remembered portal (the food gate applies on the way to
    /// the Nether). `false`, logged, when there is no way there.
    fn back_through_portal(&mut self, dim: Dim) -> bool {
        // the End is not walked into for drops: its fight is not an errand
        if dim == Dim::End {
            return false;
        }
        match crate::survival::dragon::ensure_dimension(self, dim) {
            Ok(()) => true,
            Err(why) => {
                self.say(format!("no way back to the {} for the drops: {why:?}", dim.name()));
                false
            }
        }
    }

    /// Fetch what lies at the remembered death place (dropped items last five minutes), unless
    /// that is hopeless or too dangerous; the plan is made again from what is carried either way.
    pub fn recover_drops(&mut self) -> Res<()> {
        let Some(at) = self.state.death else { return Ok(()) };
        // a record without a time is from before the timer: treat it as fresh
        let age = self.state.death_at.map_or(0, |t| now().saturating_sub(t));
        // the drops are gone after five minutes: no walk back (through the portal either) for them
        if age >= DESPAWN_SECS {
            self.say(format!("the drops at {at:?} have despawned ({age} s old): not going back"));
            self.forget_death();
            return Ok(());
        }
        // the drops lie in the dimension of the death: not in another one (the respawn is in the
        // Overworld), so go back through the portal or let them go and carry on with the re-gear
        if let (Some(died_in), Some(here)) = (self.state.death_dim, self.body.dimension()) {
            if died_in != here && !self.back_through_portal(died_in) {
                self.say(format!(
                    "the drops lie in the {} at {at:?}, not in the {}: not going back, carrying on with what is carried",
                    died_in.name(),
                    here.name()
                ));
                self.forget_death();
                return Ok(());
            }
        }
        let lost = drops_lost(&|p| self.body.block(p), at);
        let feet = self.body.feet();
        let d = |a: i32, b: i32| f64::from(a - b);
        let facts = Facts {
            age,
            distance: (d(at.0, feet.0).powi(2) + d(at.2, feet.2).powi(2)).sqrt(),
            depth: (at.1 - feet.1).unsigned_abs(),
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
            self.fetch_drops(at, age)?;
        }
        let _ = self.body.wear_best();
        self.forget_death();
        Ok(())
    }

    /// Walk to the death place (down to its height too), pick up, and sweep the drop cloud around
    /// it. The recovery counts only when items are in the bag afterwards.
    fn fetch_drops(&mut self, at: Cell, age: u64) -> Res<()> {
        let began = std::time::Instant::now();
        let late = move || age + began.elapsed().as_secs() + 5 >= DESPAWN_SECS;
        let mut gained = 0;
        for attempt in 0..2 {
            match self.travel_to(at.0, at.2, 6) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
            let near = move |c: Cell| ((c.0 - at.0).abs() + (c.1 - at.1).abs() + (c.2 - at.2).abs()) as u32 * 10;
            match self.go(&|_, c| (c.0 - at.0).abs().max((c.2 - at.2).abs()) <= 1 && (c.1 - at.1).abs() <= 1, &near) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
            let before = super::care_run::held(&self.body.carried());
            match self.body.collect(&[], 8.0) {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
            gained += super::care_run::held(&self.body.carried()).saturating_sub(before);
            if self.lost_items == 0 || gained < self.lost_items {
                gained += self.sweep_drops(at, self.lost_items.saturating_sub(gained), &late)?;
            }
            if gained > 0 || late() {
                break;
            }
            self.say(format!("nothing found at the death place (try {})", attempt + 1));
        }
        if gained > 0 {
            self.say(format!("back at the death place: {gained} items recovered"));
        } else {
            self.say("came back from the death place empty-handed");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::run::mock::Mock;
    use crate::survival::run::{Run, State};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn flat(p: crate::world::BlockPos) -> &'static str {
        if p.y >= 64 { "air" } else { "stone" }
    }

    #[test]
    fn drops_older_than_five_minutes_are_not_walked_back_for_through_the_portal() {
        let mut mock = Mock::new(flat);
        mock.dim = Some(Dim::Overworld);
        let state = State { death: Some((0, 64, 0)), death_dim: Some(Dim::Nether), death_at: Some(now() - 400), ..Default::default() };
        let mut run = Run::new(mock, state);
        let lines = Rc::new(RefCell::new(Vec::new()));
        let sink = lines.clone();
        run.log = Box::new(move |l| sink.borrow_mut().push(l.to_string()));
        run.recover_drops().unwrap();
        let lines = lines.borrow();
        assert!(lines.iter().any(|l| l.contains("despawned")), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("no way back")), "no portal walk was tried: {lines:?}");
        assert!(run.state.death.is_none());
    }
}
