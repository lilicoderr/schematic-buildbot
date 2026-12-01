use super::body::Res;
use super::endermen::*;
use std::collections::HashSet;

#[test]
fn staring_at_the_head_is_the_vanilla_test() {
    let eye = (0.0, 65.62, 0.0);
    let e = Ender { id: 1, pos: (0.0, 64.0, 10.0), angry: false };
    let (yaw, pitch) = aim_at_head(eye, &e);
    assert!(stares_at(eye, yaw, pitch, &e));
    assert!(!stares_at(eye, yaw, 90.0, &e), "looking down is safe");
    assert!(!stares_at(eye, yaw + 40.0, pitch, &e));
    // a face-on enderman 10 blocks south: yaw 0 looks along +z
    assert!(yaw.abs() < 1e-6);
}

fn world(solid: &[(i32, i32, i32)]) -> impl Fn((i32, i32, i32)) -> bool {
    let set: HashSet<_> = solid.iter().copied().collect();
    move |c| set.contains(&c)
}

fn tunnel() -> Vec<(i32, i32, i32)> {
    let mut v = vec![];
    for x in -3..=3 {
        for z in -3..=3 {
            v.push((x, 63, z));
        }
    }
    // roof at y 66 over a corridor along x at z 0, walls at z +-1 so only the ends are open
    for x in -3..=3 {
        v.push((x, 66, 0));
        v.push((x, 64, 1));
        v.push((x, 65, 1));
        v.push((x, 64, -1));
        v.push((x, 65, -1));
    }
    v
}

#[test]
fn cover_is_a_low_roof_with_at_most_one_open_side_and_no_water() {
    let solid = world(&tunnel());
    let dry = |_| false;
    // anywhere in the 2-high corridor: no enderman can step into it
    assert!(is_cover(&solid, &dry, (0, 64, 0)));
    assert!(is_cover(&solid, &dry, (3, 64, 0)));
    assert!(!is_cover(&solid, &|c| c == (0, 64, 3), (0, 64, 0)), "water near");
    // a corridor tall enough for an enderman is no cover
    let mut high = tunnel();
    high.retain(|c| c.1 != 66);
    high.extend((-3..=3).map(|x| (x, 67, 0)));
    assert!(!is_cover(&world(&high), &dry, (0, 64, 0)));
    // open ground has no roof
    assert!(!is_cover(&solid, &dry, (0, 64, 3)));
}

#[test]
fn fights_only_strong_healthy_and_dry() {
    assert!(refusal(20.0, true, false).is_none());
    assert!(refusal(20.0, false, false).is_some());
    assert!(refusal(8.0, true, false).is_some());
    assert!(refusal(20.0, true, true).is_some());
    assert_eq!(kills_for(12), 24);
}

#[test]
fn the_source_is_the_cheaper_one_that_is_possible() {
    let none = Options::default();
    assert_eq!(choose_source(12, &none), None);
    let both = Options { piglins: true, endermen: true, strong: true, gold_armor: true, ..none };
    // no gold in hand: about 250 ingots to find against 24 kills
    assert_eq!(choose_source(12, &both), Some(Source::Hunt));
    // a full purse of gold ingots makes trading the cheaper way
    let rich = Options { gold_ingots: 400, ..both };
    assert_eq!(choose_source(12, &rich), Some(Source::Barter));
    // weak: no hunting
    let weak = Options { strong: false, ..both };
    assert_eq!(choose_source(12, &weak), Some(Source::Barter));
    assert_eq!(choose_source(12, &Options { piglins: false, ..both }), Some(Source::Hunt));
}

#[derive(Default)]
struct Mock {
    pearls: u32,
    health: f32,
    strong: bool,
    rain: bool,
    seen: Vec<Ender>,
    cover: bool,
    log: Vec<&'static str>,
    kills_left: u32,
    explored: u32,
    rested: u32,
    /// Rests taken before the first explore (None: never explored).
    explore_rests: Option<u32>,
}

impl EnderBody for Mock {
    fn health(&self) -> f32 { self.health }
    fn strong(&self) -> bool { self.strong }
    fn raining(&self) -> bool { self.rain }
    fn count(&self, _: &str) -> u32 { self.pearls }
    fn endermen(&self) -> Vec<Ender> { self.seen.clone() }
    fn take_cover(&mut self) -> Res<bool> {
        self.log.push("cover");
        Ok(self.cover)
    }
    fn look_down(&mut self) -> Res<()> {
        self.log.push("down");
        Ok(())
    }
    fn stare_at(&mut self, _: i32) -> Res<()> {
        self.log.push("stare");
        Ok(())
    }
    fn fight(&mut self, _: u64) -> Res<bool> {
        self.log.push("fight");
        if self.kills_left > 0 {
            self.kills_left -= 1;
            self.pearls += 1;
        }
        Ok(true)
    }
    fn collect(&mut self, _: &[&str], _: f64) -> Res<()> { Ok(()) }
    fn explore(&mut self) -> Res<()> {
        self.explored += 1;
        self.log.push("explore");
        self.explore_rests.get_or_insert(self.rested);
        Ok(())
    }
    fn rest(&mut self, _: u64) -> Res<()> {
        self.rested += 1;
        Ok(())
    }
}

fn mock() -> Mock {
    Mock { health: 20.0, strong: true, cover: true, kills_left: 5, seen: vec![Ender { id: 1, pos: (0.0, 64.0, 9.0), angry: false }], ..Default::default() }
}

#[test]
fn hunts_from_cover_staring_only_to_aggro_and_looking_down_after() {
    let mut m = mock();
    assert_eq!(hunt(&mut m, 2).unwrap(), 2);
    assert_eq!(&m.log[..5], ["cover", "stare", "down", "fight", "down"]);
    // every stare is followed by a look down before the fight
    let s = m.log.iter().position(|l| *l == "stare").unwrap();
    assert_eq!(m.log[s + 1], "down");
}

#[test]
fn refuses_weak_rainy_coverless_and_empty_nights() {
    let mut m = Mock { strong: false, ..mock() };
    assert!(hunt(&mut m, 1).is_err() && !m.log.contains(&"fight"));
    let mut m = Mock { rain: true, ..mock() };
    assert!(hunt(&mut m, 1).is_err());
    let mut m = Mock { cover: false, ..mock() };
    assert!(hunt(&mut m, 1).is_err() && !m.log.contains(&"stare"));
    let mut m = Mock { seen: vec![], ..mock() };
    assert!(hunt(&mut m, 1).is_err() && m.explored > 5);
    // rain and low health: rest and retry before giving up
    let mut m = Mock { rain: true, ..mock() };
    assert!(hunt(&mut m, 1).is_err() && m.rested > 1);
}

#[test]
fn an_idle_hunt_takes_cover_and_waits_before_it_explores() {
    let mut m = Mock { seen: vec![], ..mock() };
    assert!(hunt(&mut m, 1).is_err());
    assert_eq!(m.log.first(), Some(&"cover"), "cover first, not a walk out of the pit");
    let before = m.explore_rests.expect("the search does explore in the end");
    assert!(before >= 1, "explored after {before} rests, must wait in cover first");
    assert!(m.explored > 5);
}

#[test]
fn take_cover_never_digs_out_of_a_walled_pit() {
    use super::endermen_live::RunEnder;
    use super::explore::Explorer;
    use super::mock::Mock as Body;
    use crate::survival::run::ctx::Run;
    use crate::survival::run::state::State;
    use crate::world::BlockPos;
    // a pit at (0,64,0) walled on four sides, no roof; a hill of stone to the +x side
    fn world(p: BlockPos) -> &'static str {
        let (x, y, z) = (p.x, p.y, p.z);
        if x == 0 && z == 0 && (64..=66).contains(&y) {
            "air"
        } else if x >= 1 || (x.abs() + z.abs() == 1 && (y == 64 || y == 65)) || y <= 63 || y == 66 {
            "stone"
        } else {
            "air"
        }
    }
    let mut body = Body::new(world);
    body.feet = (0, 64, 0);
    body.inv.items.insert("iron_pickaxe".into(), 1);
    let mut run = Run::new(body, State::default());
    let mut ender = RunEnder { run: &mut run, explorer: Explorer::default(), clue: None };
    let _ = ender.take_cover();
    assert_eq!(run.body.dug, 0, "no digging out through the pit's own wall");
    assert_eq!(run.body.feet, (0, 64, 0));
}

#[test]
fn a_pit_with_one_open_side_is_walked_out_of_not_dug_out_of() {
    use super::endermen_live::RunEnder;
    use super::explore::Explorer;
    use super::mock::Mock as Body;
    use crate::survival::run::ctx::Run;
    use crate::survival::run::state::State;
    use crate::world::BlockPos;
    // a pit at (0,64,0) with walls on three sides and no roof; its open side leads west into a
    // corridor with stone walls and roof, where the cells are cover
    fn world(p: BlockPos) -> &'static str {
        let (x, y, z) = (p.x, p.y, p.z);
        if x == 0 && z == 0 && (64..=66).contains(&y) {
            "air"
        } else if y <= 63 || y == 66 {
            "stone"
        } else if (64..=65).contains(&y) && ((x == 1 && z == 0) || (z.abs() == 1 && (-6..=0).contains(&x))) {
            // the pit's east and side walls, and the corridor's side walls
            "stone"
        } else if (64..=65).contains(&y) && z == 0 && (-6..=-1).contains(&x) {
            "air"
        } else if (64..=65).contains(&y) && z == 0 && x == -7 {
            "stone"
        } else {
            "air"
        }
    }
    let mut body = Body::new(world);
    body.feet = (0, 64, 0);
    body.inv.items.insert("iron_pickaxe".into(), 1);
    let mut run = Run::new(body, State::default());
    let found = RunEnder { run: &mut run, explorer: Explorer::default(), clue: None }.take_cover();
    assert_eq!(found.ok(), Some(true), "cover lies out through the open side");
    assert_eq!(run.body.feet, (-1, 64, 0));
    assert_eq!(run.body.dug, 0, "walking out needs no digging");
}

#[test]
fn a_rest_stops_for_a_hostile_and_a_quiet_rest_runs_its_whole_length() {
    use super::endermen_live::RunEnder;
    use super::explore::Explorer;
    use super::mock::Mock as Body;
    use crate::survival::run::ctx::Run;
    use crate::survival::run::state::State;
    use crate::world::BlockPos;
    fn flat(p: BlockPos) -> &'static str {
        if p.y <= 63 { "stone" } else { "air" }
    }
    let mut body = Body::new(flat);
    body.time = Some(0);
    body.hostiles = 1;
    let mut run = Run::new(body, State::default());
    RunEnder { run: &mut run, explorer: Explorer::default(), clue: None }.rest(15_000).unwrap();
    assert_eq!(run.body.time, Some(20), "one slice, then back to the hunt");
    run.body.hostiles = 0;
    run.body.time = Some(0);
    RunEnder { run: &mut run, explorer: Explorer::default(), clue: None }.rest(15_000).unwrap();
    assert_eq!(run.body.time, Some(300), "fifteen slices when nothing is near");
}

#[test]
fn a_tunnel_into_a_hillside_ends_in_cover() {
    // solid hill: everything at x >= 1, floor everywhere at y 63, roof of rock above
    let solid = |c: (i32, i32, i32)| c.1 <= 63 || c.0 >= 1;
    let dry = |_| false;
    let ok = |_| true;
    let plan = tunnel_plan(&solid, &dry, &ok, (0, 64, 0)).unwrap();
    assert_eq!(plan.stand, (2, 64, 0));
    assert_eq!(plan.dig.len(), 4);
    assert_eq!(plan.steps, vec![(1, 64, 0), (2, 64, 0)]);
    // gravel will not do
    assert!(tunnel_plan(&solid, &dry, &|c| c.0 != 1, (0, 64, 0)).is_none());
    // open ground: nothing to dig into
    assert!(tunnel_plan(&|c: (i32, i32, i32)| c.1 <= 63, &dry, &ok, (0, 64, 0)).is_none());
}

#[test]
fn a_warped_forest_is_found_by_its_nylium() {
    let block = |c: (i32, i32, i32)| if c == (16, 40, 8) { Some("warped_nylium") } else { Some("netherrack") };
    assert_eq!(warped_clue(&block, (0, 40, 0), 24, 48, 30), Some((16, 40, 8)));
    assert_eq!(warped_clue(&block, (0, 40, 0), 8, 48, 30), None);
    assert!(is_warped("warped_stem") && !is_warped("crimson_stem"));
}

#[test]
fn a_sword_and_food_are_enough_without_armor_but_a_sword_is_not_optional() {
    use super::endermen_live::{options, strong};
    use super::mock::Mock;
    let mut m = Mock::new(|p| if p.y < 64 { "stone" } else { "air" });
    assert!(!strong(&m), "nothing carried");
    m.inv.items.insert("stone_sword".into(), 1);
    assert!(!strong(&m), "a sword but no food and no armor");
    m.inv.items.insert("cooked_beef".into(), 4);
    assert!(strong(&m), "cover protects: no armor needed");
    assert!(options(&m).strong);
    // the search never ends in 'no endermen about': the hunt looks for them
    assert!(options(&m).endermen);
    m.inv.items.remove("stone_sword");
    assert!(!strong(&m), "food alone is not strong");
}

#[test]
fn on_open_ground_with_no_cover_a_cover_cell_is_built_and_used() {
    use super::endermen_live::RunEnder;
    use super::explore::Explorer;
    use super::mock::Mock as Body;
    use crate::survival::run::ctx::Run;
    use crate::survival::run::state::State;
    use crate::world::BlockPos;
    fn flat(p: BlockPos) -> &'static str {
        if p.y < 64 { "stone" } else { "air" }
    }
    let mut body = Body::new(flat);
    body.feet = (0, 64, 0);
    body.inv.add("cobblestone", 20, None);
    let mut run = Run::new(body, State::default());
    let found = RunEnder { run: &mut run, explorer: Explorer::default(), clue: None }.take_cover();
    assert_eq!(found.ok(), Some(true), "a hut is built where the bot stands");
    assert_eq!(run.body.feet, (0, 64, 0), "built on the spot, no walk");
    assert_eq!(run.body.get(BlockPos::new(0, 66, 0)), "cobblestone", "the roof is laid");
}

#[test]
fn lava_beside_the_spot_sends_the_bot_to_a_dry_one_before_it_builds() {
    use super::endermen_live::RunEnder;
    use super::explore::Explorer;
    use super::mock::Mock as Body;
    use crate::survival::run::ctx::Run;
    use crate::survival::run::state::State;
    use crate::world::BlockPos;
    fn lava_flat(p: BlockPos) -> &'static str {
        if p.y < 64 {
            "stone"
        } else if p == BlockPos::new(1, 64, 0) {
            "lava"
        } else {
            "air"
        }
    }
    let mut body = Body::new(lava_flat);
    body.feet = (0, 64, 0);
    body.inv.add("cobblestone", 20, None);
    let mut run = Run::new(body, State::default());
    let found = RunEnder { run: &mut run, explorer: Explorer::default(), clue: None }.take_cover();
    assert_eq!(found.ok(), Some(true));
    let f = run.body.feet;
    assert_ne!(f, (0, 64, 0), "lava is next to the first spot: another one is picked");
    assert_eq!(run.body.get(BlockPos::new(f.0, f.1 + 2, f.2)), "cobblestone", "the roof is laid there");
    assert_eq!(run.body.get(BlockPos::new(1, 64, 0)), "lava", "the lava is left alone");
}
