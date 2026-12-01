//! The stage-3 executor: find a fortress, walk to a blaze spawner, build the cover, and run
//! `blaze::decide` every tick through the body until enough rods are carried. Generic over
//! [`Body`]; a body that cannot fight a camp (`camp_move`) ends the run `Stuck`. **Not live-tested.**

use super::blaze::{choose_spot, cover_cells, decide, Act, BlazeView, Camp, Spot, CROWD_COUNT, IDLE_SECS, RESUME_HEALTH};
use std::time::Instant;
use super::fortress::{fortress_in_sight, pick_axis, sweep, Target};
use super::world::View;
use crate::survival::run::body::CampMove;
use crate::survival::run::{Body, Outcome, Run};
use crate::world::BlockPos;

/// The blazes close enough to matter (others stay tracked from far fortress corners).
fn near_blazes<B: Body>(body: &B) -> Vec<crate::survival::run::body::BlazeSeen> {
    body.blazes().into_iter().filter(|b| b.distance < 40.0).collect()
}

/// Camp ticks before the run gives up.
const MAX_TICKS: u32 = 100_000;
/// The camp's own clock: ticks pass as fast as the bot acts, not as fast as the game.
const CAMP_TIME: std::time::Duration = std::time::Duration::from_secs(22 * 60);
const SWEEP_POINTS: usize = 8;
const SWEEP_STEP: i32 = 200;
const SCAN: i32 = 96;
/// Ticks until a sword swing is charged again.
const CHARGE: u32 = 13;
/// Rest steps (0.5 s each) before a recovery gives up.
const RECOVER_STEPS: u32 = 1200;
/// Half seconds a retreat from a wave lasts at most.
const HIDE_STEPS: u32 = 30;
/// Ticks after a retreat before the next one.
const HIDE_COOLDOWN: u32 = 400;
/// Ticks the shield stays up once a fireball is seen on its way.
const SHIELD_HOLD: u32 = 8;
/// Ticks without a new walk out of the cover.
const ADVANCE_COOLDOWN: u32 = 60;
/// A walk-up goes no farther than this from the stand.
const ADVANCE_FROM_COVER: i32 = 8;

struct Seen<'a, B: Body>(&'a B);

impl<B: Body> View for Seen<'_, B> {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        self.0.block(p)
    }
    fn fluid_level(&self, _p: BlockPos) -> Option<u8> {
        None
    }
}

/// A loaded spawner block within `SCAN` blocks of the bot.
fn find_spawner<B: Body>(body: &B) -> Option<BlockPos> {
    let f = body.feet();
    let mut best: Option<(i32, BlockPos)> = None;
    for dx in -SCAN..=SCAN {
        for dz in -SCAN..=SCAN {
            for dy in -16..=16 {
                let p = BlockPos::new(f.0 + dx, f.1 + dy, f.2 + dz);
                if body.block(p) == Some("spawner") && best.is_none_or(|b| dx * dx + dz * dz < b.0) {
                    best = Some((dx * dx + dz * dz, p));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// Walk the search points (the seed's fortresses, else a sweep along an axis) until a spawner
/// is loaded; bricks in sight make the bot look around the point too.
fn locate<B: Body>(run: &mut Run<B>, targets: &[Target]) -> Option<BlockPos> {
    let f = run.body.feet();
    let points: Vec<(i32, i32)> = if targets.is_empty() { sweep((f.0, f.2), pick_axis((f.0, f.2)), SWEEP_STEP, SWEEP_POINTS) } else { targets.iter().map(|t| (t.x, t.z)).collect() };
    for (x, z) in points {
        if let Some(s) = find_spawner(&run.body) {
            return Some(s);
        }
        // a failed walk only means this point is out of reach: try the next
        let _ = run.travel_to(x, z, 8);
        let here = run.body.feet();
        if find_spawner(&run.body).is_none() && fortress_in_sight(&Seen(&run.body), BlockPos::new(here.0, here.1, here.2), 8) {
            for (dx, dz) in [(24, 0), (0, 24), (-24, 0), (0, -24)] {
                let _ = run.travel_to(x + dx, z + dz, 8);
                if find_spawner(&run.body).is_some() {
                    break;
                }
            }
        }
    }
    find_spawner(&run.body)
}

/// The two cells of the open side: sealed while resting, so the stand is closed on all sides.
fn gate(spot: Spot) -> [BlockPos; 2] {
    let f = spot.feet;
    [BlockPos::new(f.x + spot.open.0, f.y, f.z + spot.open.1), BlockPos::new(f.x + spot.open.0, f.y + 1, f.z + spot.open.1)]
}

/// Place one cover cell and say so when it is refused. A cell that is the face neighbour of the
/// stand at feet + 2 is placed from a jump (the roof over the stand is not in sight from the floor);
/// every other cell is placed from the floor, against a face the stand can see.
fn place_cell<B: Body>(run: &mut Run<B>, item: &str, c: BlockPos, feet: BlockPos) {
    let jump = c.y == feet.y + 2 && (c.x - feet.x).abs() + (c.z - feet.z).abs() == 1;
    let r = if jump { run.body.place_jump_at(item, c) } else { run.body.place_at(item, c) };
    if let Err(e) = r {
        run.say(format!("blaze cover: {c:?} not placed ({}): {e}", if jump { "from a jump" } else { "from the floor" }));
    }
}

/// The cover's order: the ring at feet level, then head level, then the roof; on the roof the
/// face neighbours first (jumped to), then the corners, then the centre (against a neighbour).
fn cover_order(mut cells: Vec<BlockPos>, feet: BlockPos) -> Vec<BlockPos> {
    let roof_rank = |c: &BlockPos| {
        let d = (c.x - feet.x).abs() + (c.z - feet.z).abs();
        match d {
            1 => 0,
            2 => 1,
            _ => 2,
        }
    };
    cells.sort_by_key(|c| (c.y, if c.y == feet.y + 2 { roof_rank(c) } else { 0 }));
    cells
}

/// Close the open side, eat and rest until `RESUME_HEALTH`, open it again.
fn recover<B: Body>(run: &mut Run<B>, spot: Spot, item: &str) -> Result<(), String> {
    // back into the stand first: a sealed gate is no use to a bot standing outside it
    let _ = run.travel_to(spot.feet.x, spot.feet.z, 0);
    let cells = gate(spot);
    for c in cells {
        place_cell(run, item, c, spot.feet);
    }
    let mut steps = 0;
    while run.body.health() < RESUME_HEALTH {
        steps += 1;
        if steps > RECOVER_STEPS {
            return Err("blaze camp: could not recover in cover".into());
        }
        if run.body.eat().is_err() {
            run.body.rest(500).map_err(|e| format!("blaze camp: {e}"))?;
        }
    }
    for c in cells {
        if let Err(e) = run.body.dig(c) {
            run.say(format!("blaze cover: {c:?} not opened: {e}"));
        }
    }
    Ok(())
}

/// Seal the open side and wait out a wave: until at most `CROWD_COUNT` blazes are near, or
/// `HIDE_STEPS` half seconds passed (health regrows meanwhile); then open it again.
fn hide<B: Body>(run: &mut Run<B>, spot: Spot, item: &str) -> Result<(), String> {
    let _ = run.travel_to(spot.feet.x, spot.feet.z, 0);
    let cells = gate(spot);
    for c in cells {
        place_cell(run, item, c, spot.feet);
    }
    for _ in 0..HIDE_STEPS {
        run.body.rest(500).map_err(|e| format!("blaze camp: {e}"))?;
        if near_blazes(&run.body).iter().filter(|b| b.distance <= 10.0).count() <= CROWD_COUNT {
            break;
        }
    }
    for c in cells {
        if let Err(e) = run.body.dig(c) {
            run.say(format!("blaze cover: {c:?} not opened: {e}"));
        }
    }
    Ok(())
}

fn camp<B: Body>(run: &mut Run<B>, n: u32, spot: Spot, item: &str) -> Outcome {
    let mut swing = CHARGE;
    let (mut last_event, mut last_health, mut last_act) = (Instant::now(), run.body.health(), String::new());
    let started = Instant::now();
    // committed moves: the shield stays up until `shield_until`, no walk-up before `advance_after`
    let (mut shield_until, mut advance_after, mut hide_after, mut incoming_seen) = (0u32, 0u32, 0u32, false);
    for tick in 0..MAX_TICKS {
        if started.elapsed() > CAMP_TIME {
            break;
        }
        let rods = run.body.count("blaze_rod");
        if rods >= n {
            return Outcome::Done;
        }
        // apply what the server sent since the last tick (the tracker is blind otherwise)
        let _ = run.body.rest(1);
        let seen = near_blazes(&run.body);
        let views = seen.iter().map(|b| BlazeView { distance: b.distance, sees_me: b.sees_me, volley: b.volley, eye_dist: b.eye_dist, dy: b.dy, health: b.health, line: b.line }).collect();
        let arrows = if run.body.has_bow() { run.body.count("arrow") as i32 } else { 0 };
        if run.body.health() < last_health {
            last_event = Instant::now();
        }
        last_health = run.body.health();
        let incoming = seen.iter().any(|b| b.incoming);
        if incoming && !incoming_seen {
            shield_until = tick + SHIELD_HOLD;
        }
        incoming_seen = incoming;
        let c = Camp { incoming, hold_shield: tick < shield_until, cooling: tick < advance_after, hide_cooling: tick < hide_after, idle: last_event.elapsed().as_secs_f64() >= IDLE_SECS, health: run.body.health(), rods, in_fire: run.body.on_fire(), shield: run.body.has_shield(), has_food: true, arrows, swing_ready: swing >= CHARGE, blazes: views };
        let before = seen.len();
        let act = decide(&c);
        let name = format!("{:?}", std::mem::discriminant(&act));
        if tick % 60 == 0 || name != last_act {
            last_act = name;
            let near: Vec<String> = seen.iter().map(|b| format!("{:.0}{}", b.distance, if b.sees_me { "s" } else { "" })).collect();
            run.say(format!("blaze camp: hp {:.0} rods {rods} blazes {near:?} {act:?}", c.health));
        }
        let moved = match act {
            Act::Recover => match recover(run, spot, item) {
                Ok(()) => Ok(()),
                Err(e) => return Outcome::Stuck(e),
            },
            Act::Hide => {
                hide_after = tick + HIDE_COOLDOWN;
                run.say(format!("blaze camp: {} blazes near, hiding", near_blazes(&run.body).len()));
                match hide(run, spot, item) {
                    Ok(()) => Ok(()),
                    Err(e) => return Outcome::Stuck(e),
                }
            }
            Act::Done => return Outcome::Done,
            Act::StepOutOfFire => run.body.camp_move(CampMove::StepOutOfFire),
            Act::Shield(i) => {
                run.body.camp_move(CampMove::Shield(seen[i].id))
            }
            Act::Strike(i) => {
                swing = 0;
                run.body.camp_move(CampMove::Strike(seen[i].id))
            }
            Act::Shoot(i) => {
                // the bow in hand: the sword needs its charge again after the swap back
                swing = 0;
                run.body.camp_move(CampMove::Shoot(seen[i].id))
            }
            Act::Advance(i) => {
                let (x, z) = seen[i].at;
                // never far from the cover, and back into it afterwards
                if (x - spot.feet.x).abs().max((z - spot.feet.z).abs()) <= ADVANCE_FROM_COVER {
                    if let Err(e) = run.travel_to(x, z, 2) {
                        run.say(format!("blaze camp: advance failed: {e}"));
                        let _ = run.body.rest(300);
                    }
                    let out = run.body.feet();
                    run.say(format!("blaze camp: walked out to ({x}, {z}), now at {out:?}"));
                    // out in the open the fight goes on from here (bow, sword, shield); with
                    // nothing in sight there is no reason to stay out of the cover
                    let _ = run.body.rest(1);
                    if !near_blazes(&run.body).iter().any(|b| b.sees_me) {
                        let _ = run.travel_to(spot.feet.x, spot.feet.z, 0);
                        let back = run.body.feet();
                        let (dx, dz) = (back.0 - spot.feet.x, back.2 - spot.feet.z);
                        if dx * dx + dz * dz <= 4 {
                            run.say("blaze camp: back at stand");
                        } else {
                            run.say(format!("blaze camp: not back at stand, at {back:?}"));
                        }
                    }
                } else {
                    let _ = run.body.rest(300);
                }
                advance_after = tick + ADVANCE_COOLDOWN;
                last_event = Instant::now();
                Ok(())
            }
            Act::Eat => {
                // health regrows from a full stomach too: a refused meal only means rest
                if run.body.eat().is_err() {
                    run.body.rest(50)
                } else {
                    Ok(())
                }
            }
            Act::Wait => run.body.rest(50),
        };
        if let Err(e) = moved {
            return Outcome::Stuck(format!("blaze camp: {e}"));
        }
        swing += 1;
        if near_blazes(&run.body).len() < before {
            last_event = Instant::now();
            // a kill: the rod (50%) lies where the blaze died
            let _ = run.body.collect(&["blaze_rod"], 8.0);
        }
    }
    Outcome::Stuck("blaze camp: out of time".into())
}

/// Stage 3: carry `n` blaze rods. `targets` are fortress positions from a user seed (empty: sweep).
pub fn blaze_rods<B: Body>(run: &mut Run<B>, n: u32, targets: &[Target]) -> Outcome {
    if run.body.count("blaze_rod") >= n {
        return Outcome::Done;
    }
    let Some(spawner) = locate(run, targets) else { return Outcome::Stuck("no fortress spawner found".into()) };
    run.say(format!("blaze camp: spawner at {spawner:?}"));
    let Some(spot) = choose_spot(&Seen(&run.body), spawner) else { return Outcome::Stuck("no safe place to stand near the spawner".into()) };
    if let Err(e) = run.travel_to(spot.feet.x, spot.feet.z, 4) {
        return Outcome::Stuck(format!("cannot reach the stand: {e}"));
    }
    // the column alone is not enough: a fortress has floors above and below (live stage 3a left
    // the bot on a roof 4 blocks over the stand, walled in and out of the blazes' sight)
    let want = (spot.feet.x, spot.feet.y, spot.feet.z);
    let level = move |c: crate::nav::Cell| c.1 == want.1 && (c.0 - want.0).abs() + (c.2 - want.2).abs() <= 2;
    if !level(run.body.feet()) {
        let dist = move |c: crate::nav::Cell| ((c.0 - want.0).abs() + (c.1 - want.1).abs() * 2 + (c.2 - want.2).abs()) as u32;
        // a fortress is a maze of stairs: a failed plan is retried from where the walk ended
        let mut last = String::new();
        for _ in 0..3 {
            match run.go(&|_, c| level(c), &|c| dist(c) * 10) {
                Ok(()) => break,
                Err(e) => {
                    last = e.to_string();
                    let _ = run.travel_to(spot.feet.x, spot.feet.z, 4);
                }
            }
        }
        if !level(run.body.feet()) && run.body.feet().1 != want.1 {
            return Outcome::Stuck(format!("cannot reach the stand level: {last}"));
        }
    }
    // the cover is built around where the bot really stands, not around the chosen cell
    let spot = {
        let f = run.body.feet();
        let here = BlockPos::new(f.0, f.1, f.2);
        if here != spot.feet && super::world::open(&Seen(&run.body), here) {
            let (dx, dz) = (spawner.x - here.x, spawner.z - here.z);
            let open = if dx.abs() >= dz.abs() { (dx.signum(), 0) } else { (0, dz.signum()) };
            Spot { feet: here, open }
        } else {
            spot
        }
    };
    run.say(format!("blaze camp: stand {:?} open {:?}, at {:?}", spot.feet, spot.open, run.body.feet()));
    let _ = run.body.wear_best();
    let item = ["cobblestone", "netherrack", "blackstone", "cobbled_deepslate", "dirt", "oak_planks"].into_iter().max_by_key(|i| run.body.count(i)).unwrap_or("cobblestone");
    run.say(format!("blaze camp: cover from {item} x{}", run.body.count(item)));
    for cell in cover_order(cover_cells(&Seen(&run.body), spot), spot.feet) {
        if run.body.count(item) == 0 {
            run.say("blaze camp: the cover item ran out; fighting with what stands");
            break;
        }
        // a cell already filled is not listed; a refused one is said, and the camp keeps the rest
        place_cell(run, item, cell, spot.feet);
    }
    run.say("blaze camp: cover done");
    camp(run, n, spot, item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::run::mock::Mock;
    use crate::survival::run::state::State;

    fn quiet_run(m: Mock) -> Run<Mock> {
        let mut run = Run::new(m, State::default());
        run.log = Box::new(|_| {});
        run
    }

    fn nether(p: BlockPos) -> &'static str {
        if p == BlockPos::new(10, 64, 0) {
            "spawner"
        } else if p.y <= 63 {
            "netherrack"
        } else {
            "air"
        }
    }

    fn mock() -> Mock {
        let mut m = Mock::new(nether);
        m.inv.items.insert("cobblestone".into(), 40);
        m.blazes = vec![(1, 20.0), (2, 20.0), (3, 20.0)];
        m
    }

    #[test]
    fn it_builds_the_cover_and_kills_the_blazes_for_their_rods() {
        let mut run = quiet_run(mock());
        assert_eq!(blaze_rods(&mut run, 3, &[]), Outcome::Done);
        assert_eq!(run.body.count("blaze_rod"), 3);
        assert!(run.body.changed.values().filter(|b| **b == "cobblestone").count() >= 14, "the cover stands");
        assert!(run.body.camp_log.iter().all(|m| matches!(m, CampMove::Strike(_))));
    }

    #[test]
    fn a_spawner_far_into_the_fortress_is_found_from_its_first_corner() {
        // live stage 3a: the seed gives one fortress corner; the spawner room can be 60+ blocks away
        fn far(p: BlockPos) -> &'static str {
            if p == BlockPos::new(60, 64, 5) { "spawner" } else if p.y <= 63 { "netherrack" } else { "air" }
        }
        let mut m = Mock::new(far);
        m.inv.items.insert("cobblestone".into(), 40);
        m.blazes = vec![(1, 20.0)];
        let mut run = quiet_run(m);
        assert_eq!(blaze_rods(&mut run, 1, &[Target { x: 0, z: 0, distance: 0 }]), Outcome::Done);
    }

    #[test]
    fn a_failed_meal_does_not_end_the_camp() {
        // live stage 3a: health 12 with a full stomach -> eat() said "not hungry" -> Stuck
        let mut m = mock();
        m.health = 12.0;
        m.blazes = Vec::new();
        let mut run = quiet_run(m);
        assert!(!matches!(blaze_rods(&mut run, 3, &[]), Outcome::Stuck(w) if w.contains("hungry") || w.contains("no food")));
    }

    #[test]
    fn it_seals_the_stand_and_rests_when_hurt_then_fights_on() {
        let mut m = mock();
        m.health = 8.0;
        m.meals = 3;
        let mut run = quiet_run(m);
        assert_eq!(blaze_rods(&mut run, 3, &[]), Outcome::Done);
        assert!(run.body.health() >= RESUME_HEALTH);
        assert!(run.body.meals < 3, "it ate in cover");
    }

    #[test]
    fn it_gives_up_only_when_cover_cannot_heal_it() {
        let mut m = mock();
        m.health = 8.0;
        m.hunger = 0;
        let mut run = quiet_run(m);
        assert!(matches!(blaze_rods(&mut run, 3, &[]), Outcome::Stuck(w) if w.contains("recover")));
    }

    #[test]
    fn no_spawner_in_reach_is_stuck_not_a_hang() {
        fn empty(p: BlockPos) -> &'static str {
            if p.y <= 63 { "netherrack" } else { "air" }
        }
        let mut run = quiet_run(Mock::new(empty));
        assert!(matches!(blaze_rods(&mut run, 3, &[]), Outcome::Stuck(w) if w.contains("no fortress")));
    }
}
