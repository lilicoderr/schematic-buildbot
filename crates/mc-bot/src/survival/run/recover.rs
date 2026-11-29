//! After a death: come back to life, try to fetch the things, carry on with a new plan.

use super::body::{Body, Fail, Res};
use super::ctx::Run;

impl<B: Body> Run<B> {
    pub fn recover(&mut self) -> Res<()> {
        let died_at = self.body.feet();
        self.say(format!("died at {died_at:?}"));
        self.state.death = Some(died_at);
        self.state.save();
        self.body.respawn()?;
        self.recover_drops()
    }

    /// Fetch what lies at the remembered death place (dropped items last five minutes).
    pub fn recover_drops(&mut self) -> Res<()> {
        let Some(at) = self.state.death else { return Ok(()) };
        let walked = self.travel_to(at.0, at.2, 3).and_then(|()| self.body.collect(&[], 8.0));
        match walked {
            Ok(()) => self.say("back at the death place"),
            Err(Fail::Soft(why)) => self.say(format!("could not get the dropped things: {why}")),
            Err(e) => return Err(e),
        }
        self.state.death = None;
        self.state.save();
        Ok(())
    }
}
