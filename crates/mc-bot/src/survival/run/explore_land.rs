//! Looking further over land: a growing spiral, after the seed's forest if one is known.

use super::body::{Body, Fail, Res};
use super::ctx::Run;
use super::explore::{spiral, Explorer};

const LEG: i32 = 40;

impl<B: Body> Run<B> {
    pub fn explore_surface(&mut self, explorer: &mut Explorer) -> Res<()> {
        if self.hurt && self.body.is_night() {
            self.body.rest(1000)?;
            return super::body::soft("too hurt to travel over land at night");
        }
        let armed = super::gear_pick::best_sword(&self.body.carried()).is_some();
        if !super::care::may_go_out(self.body.is_night(), armed) {
            self.body.rest(1000)?;
            return super::body::soft("no sword: not travelling over land at night");
        }
        let here = self.body.feet();
        let home = *self.state.home.get_or_insert(here);
        explorer.waypoint += 1;
        let (x, z) = spiral(explorer.waypoint);
        let (x, z) = (home.0 + x * LEG, home.2 + z * LEG);
        self.say(format!("looking around: toward {x} {z}"));
        // the far waypoint may be out of reach from a tunnel: try nearer points on the way
        let mut why = String::new();
        for k in [1, 2, 4, 8] {
            let (tx, tz) = (here.0 + (x - here.0) / k, here.2 + (z - here.2) / k);
            match self.travel_to(tx, tz, 6) {
                Ok(()) => return Ok(()),
                Err(Fail::Soft(w)) => why = w,
                Err(e) => return Err(e),
            }
        }
        // no progress at all: say why and wait, so that retries are not made in the same second
        self.say(format!("could not move toward {x} {z}: {why}"));
        self.body.rest(2000)?;
        Ok(())
    }

    /// Once per task, head for the place the seed hint names for wood.
    pub fn follow_wood_hint(&mut self, explorer: &mut Explorer) -> Res<bool> {
        let here = self.body.feet();
        let place = self.wood_hint.as_ref().and_then(|hint| hint(here.0, here.2));
        let Some((x, z)) = place.filter(|p| !explorer.hinted && (p.0 - here.0).abs() + (p.1 - here.2).abs() > 48) else {
            return Ok(false);
        };
        explorer.hinted = true;
        self.say(format!("the seed puts a forest near {x} {z}"));
        match self.travel_to(x, z, 12) {
            Ok(()) => {
                self.state.home = Some(self.body.feet());
                Ok(true)
            }
            Err(Fail::Soft(why)) => {
                self.say(why);
                Ok(true)
            }
            Err(e) => Err(e),
        }
    }
}
