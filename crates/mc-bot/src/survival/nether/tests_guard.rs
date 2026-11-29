//! The watched body: danger stops a walk, digging stays where allowed, and a failed lava cast
//! takes the lava back and gets away.

use super::body::NetherBody;
use super::guarded::{danger, Host, Watched};
use super::cast_frame::{plan_frame_cast, CastStep};
use super::frame::{Axis, Frame};
use super::refill::SourceBook;
use super::run;
use super::run_frame::cast_frame;
use super::travel::no_guard;
use super::tests_build::Fake;
use super::world::synth::Synth;
use super::world::View;
use crate::survival::act::error::{fail, Result};
use crate::survival::run::protect::{Area, Rules};
use crate::world::BlockPos;

/// Lets `steps` looks pass, then reports trouble.
struct Test {
    fake: Fake,
    steps: u32,
}

impl Host for Test {
    type Body = Fake;
    fn body(&self) -> &Fake {
        &self.fake
    }
    fn body_mut(&mut self) -> &mut Fake {
        &mut self.fake
    }
    fn watch(&mut self) -> Result<()> {
        let Some(left) = self.steps.checked_sub(1) else { return fail("a mob") };
        self.steps = left;
        Ok(())
    }
}

fn watched(world: Synth, steps: u32, rules: Rules) -> Watched<Test> {
    let fake = Fake::new(world, (0, 64, 0), &[("cobblestone", 20)]);
    Watched { host: Test { fake, steps }, rules }
}

#[test]
fn fire_lava_damage_and_low_health_are_dangers() {
    let mut w = Synth::flat("stone");
    assert_eq!(danger(&w, (0, 64, 0), 20.0, 20.0), None);
    assert!(danger(&w, (0, 64, 0), 18.0, 20.0).unwrap().contains("damage"));
    assert!(danger(&w, (0, 64, 0), 10.0, 10.0).unwrap().contains("low"));
    w.set(BlockPos::new(1, 64, 0), "lava");
    assert!(danger(&w, (0, 64, 0), 20.0, 20.0).unwrap().contains("beside"));
    w.set(BlockPos::new(0, 64, 0), "fire");
    assert!(danger(&w, (0, 64, 0), 20.0, 20.0).unwrap().contains("fire"));
}

#[test]
fn a_walk_is_checked_at_every_step_but_a_retreat_is_not_held_up() {
    let route: Vec<_> = (0..=4).map(|x| (x, 64, 0)).collect();
    let mut body = watched(Synth::flat("stone"), 2, Rules::default());
    assert!(body.walk(&route).is_err());
    assert_eq!(body.cell(), (2, 64, 0));
    body.escape(&route[2..]).expect("retreat");
    assert_eq!(body.cell(), (4, 64, 0));
    // lava that appeared on the way is seen before stepping beside it
    let mut w = Synth::flat("stone");
    w.set(BlockPos::new(3, 63, 0), "lava");
    let mut body = watched(w, 100, Rules::default());
    assert!(body.walk(&route).is_err());
    assert!(body.cell().0 < 3);
}

#[test]
fn digging_stays_where_allowed_and_only_own_blocks_are_taken_back() {
    let rules = Rules { within: Some(Vec::new()), ..Rules::default() };
    let mut body = watched(Synth::flat("stone"), 100, rules);
    let floor = BlockPos::new(1, 63, 0);
    assert!(body.dig(floor).is_err() && body.is_protected(floor));
    // somebody else's cobblestone where a temporary block was planned
    let theirs = BlockPos::new(2, 64, 0);
    body.host.fake.world.set(theirs, "cobblestone");
    assert!(run::take_back(&mut body, "cobblestone", theirs).is_err());
    assert_eq!(body.block(theirs), Some("cobblestone"));
    // protected areas are never placed in
    body.rules.areas.push(Area::new((5, 5), (6, 6)));
    assert!(body.place("cobblestone", BlockPos::new(5, 64, 5)).is_err());
}

#[test]
fn a_failed_cast_takes_the_lava_back_and_retreats() {
    let mut w = Synth::flat("stone");
    w.fill((15, 20), (63, 63), (-3, 4), "lava");
    let frame = Frame { origin: BlockPos::new(0, 64, 0), axis: Axis::X, front: 1 };
    let start = (1, 64, 8);
    let plan = plan_frame_cast(&w, &frame, start).expect("a plan");
    let pack = [("cobblestone", 640), ("bucket", 1), ("water_bucket", 1), ("flint_and_steel", 1)];
    let mut body = Fake::new(w, start, &pack);
    body.dry_water = true;
    let first = plan.steps.iter().find_map(|s| match s {
        CastStep::Cast(c) => Some(c.target),
        _ => None,
    });
    let target = first.expect("a cast");
    let mut book = SourceBook::default();
    let error = cast_frame(&mut body, &frame, &plan, "cobblestone", &mut book, &mut no_guard).unwrap_err().to_string();
    assert!(error.contains("lava secured, retreated"), "{error}");
    assert_ne!(body.block(target), Some("lava"));
    assert_eq!(body.count("lava_bucket"), 1, "the lava is back in the bucket");
    let c = body.cell();
    assert!((c.0 - target.x).abs().max((c.2 - target.z).abs()) >= 5, "{c:?}");
}
