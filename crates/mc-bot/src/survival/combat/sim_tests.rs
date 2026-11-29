//! Many-mob scenarios on synthetic worlds. Every tick checks the safety rules inside [`Sim`];
//! these check how each fight ends. Not live proof.

use super::grid::{Kind, TestGrid};
use super::sim::{End, Outcome, Sim};
use super::threat::Strength;
use std::sync::mpsc;
use std::time::Duration;

const ZOMBIE: i32 = 124;
const SKELETON: i32 = 91;
const CREEPER: i32 = 23;
const SPIDER: i32 = 100;

const IRON: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 };
const STONE: Strength = Strength { weapon_damage: 5.0, armor_points: 0, shield: true, health: 20.0, food: 20 };

/// Run in its own thread so that a hang fails the test instead of stalling the suite.
fn run(name: &str, make: impl FnOnce() -> Sim + Send + 'static) -> Outcome {
    let (send, receive) = mpsc::channel();
    let worker = std::thread::spawn(move || send.send(make().run(1500)));
    match receive.recv_timeout(Duration::from_secs(240)) {
        Ok(r) => {
            println!("SIM {name}: {r:?}");
            // the cost of the worst single decision is deterministic: catch a search that grows
            assert!(r.worst_lookups < 2_000_000, "{name}: {r:?}");
            r
        }
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("{name}: the fight loop hung"),
        Err(_) => std::panic::resume_unwind(worker.join().expect_err("the worker panicked")),
    }
}

fn survived(name: &str, make: impl FnOnce() -> Sim + Send + 'static) -> Outcome {
    let r = run(name, make);
    assert!(r.end != End::Died, "{name}: {r:?}");
    r
}

fn won(name: &str, make: impl FnOnce() -> Sim + Send + 'static) -> Outcome {
    let r = run(name, make);
    assert!(r.end == End::Won && r.dead_end_entries <= 1, "{name}: {r:?}");
    r
}

fn open(me: Strength, mobs: &'static [(i32, f64, f64)]) -> impl FnOnce() -> Sim + Send {
    move || Sim::new(TestGrid::flat(64), me, (0.5, 0.5), mobs)
}

#[test]
fn three_zombies() {
    const MOBS: &[(i32, f64, f64)] = &[(ZOMBIE, 10.5, 0.5), (ZOMBIE, 11.5, 3.5), (ZOMBIE, 9.5, -4.5)];
    won("3 zombies iron", open(IRON, MOBS));
    won("3 zombies stone", open(STONE, MOBS));
}

#[test]
fn five_zombies() {
    const MOBS: &[(i32, f64, f64)] = &[(ZOMBIE, 10.5, 0.5), (ZOMBIE, 11.5, 3.5), (ZOMBIE, 9.5, -4.5), (ZOMBIE, 13.5, 1.5), (ZOMBIE, 12.5, -2.5)];
    won("5 zombies iron", open(IRON, MOBS));
    // too much for stone gear: it gets away instead
    survived("5 zombies stone", open(STONE, MOBS));
}

#[test]
fn two_skeletons() {
    won("2 skeletons iron", open(IRON, &[(SKELETON, 12.5, 4.5), (SKELETON, 12.5, -3.5)]));
    // with something to hide behind
    won("2 skeletons pillar", || {
        let mut g = TestGrid::flat(64);
        g.fill((4, 64, -2), (4, 66, 1), Kind::Solid);
        Sim::new(g, STONE, (0.5, 0.5), &[(SKELETON, 13.5, 5.5), (SKELETON, 13.5, -4.5)])
    });
}

#[test]
fn two_creepers() {
    let r = won("2 creepers iron", open(IRON, &[(CREEPER, 10.5, 0.5), (CREEPER, 2.5, 12.5)]));
    assert_eq!((r.blasts, r.kills), (0, 2));
}

#[test]
fn a_mixed_group() {
    won("mixed iron", open(IRON, &[(ZOMBIE, 10.5, 0.5), (ZOMBIE, 9.5, 5.5), (SKELETON, 14.5, -5.5), (CREEPER, -12.5, 3.5), (SPIDER, -8.5, -8.5)]));
}

const RING: &[(i32, f64, f64)] = &[
    (ZOMBIE, 8.5, 0.5), (ZOMBIE, -7.5, 0.5), (ZOMBIE, 0.5, 8.5), (ZOMBIE, 0.5, -7.5),
    (ZOMBIE, 6.5, 6.5), (ZOMBIE, -5.5, 6.5), (ZOMBIE, 6.5, -5.5), (ZOMBIE, -5.5, -5.5),
];

/// The live arena in which stone gear died by waiting for the ring to close.
#[test]
fn four_zombies_from_four_sides() {
    const MOBS: &[(i32, f64, f64)] = &[(ZOMBIE, 9.5, 0.5), (ZOMBIE, -8.5, 0.5), (ZOMBIE, 0.5, 9.5), (ZOMBIE, 0.5, -8.5)];
    won("4 sides iron", open(IRON, MOBS));
    survived("4 sides stone", open(STONE, MOBS));
}

#[test]
fn surrounded_in_open_ground() {
    // eight at once: alive by running or by walling itself in
    survived("surrounded iron", open(IRON, RING));
    survived("surrounded stone", open(STONE, RING));
}

/// A closed alley three wide running east from the bot, which stands at its mouth.
fn alley() -> TestGrid {
    let mut g = TestGrid::flat(64);
    g.fill((2, 64, -2), (16, 66, -2), Kind::Solid);
    g.fill((2, 64, 2), (16, 66, 2), Kind::Solid);
    g.fill((16, 64, -2), (16, 66, 2), Kind::Solid);
    g
}

#[test]
fn a_dead_end_arena() {
    let r = won("alley 3 zombies", || Sim::new(alley(), IRON, (0.5, 0.5), &[(ZOMBIE, -10.5, 0.5), (ZOMBIE, -9.5, 4.5), (ZOMBIE, -9.5, -4.5)]));
    // knockback may throw it in once; the routes it chooses are checked on every tick
    assert!(r.dead_end_entries <= 1, "{r:?}");
    let r = survived("alley weak", || {
        let weak = Strength { health: 7.0, ..STONE };
        Sim::new(alley(), weak, (0.5, 0.5), &[(ZOMBIE, -10.5, 0.5), (ZOMBIE, -9.5, 4.5), (ZOMBIE, -9.5, -4.5), (ZOMBIE, -12.5, 1.5)])
    });
    assert_eq!(r.dead_end_entries, 0, "{r:?}");
}

/// Hit and run: the bot swings when charged and walks out of reach in that same tick, so a lone
/// zombie never gets more than one blow in.
#[test]
fn hit_and_run_against_zombies() {
    let one = survived("hit-run 1 zombie", open(STONE, &[(ZOMBIE, 9.5, 0.5)]));
    assert!(one.taken <= 3.0 && one.kills == 1, "{one:?}");
    let two = survived("hit-run 2 zombies", open(STONE, &[(ZOMBIE, 9.5, 0.5), (ZOMBIE, 10.5, 3.5)]));
    assert!(two.taken <= 6.0 && two.kills == 2, "{two:?}");
}

/// A lone skeleton: arrows are walked out of or blocked just before they land, never taken, and
/// the shield is up only a small part of the time.
#[test]
fn arrows_are_dodged_or_blocked_in_time() {
    let r = run("lone skeleton", open(IRON, &[(SKELETON, 12.5, 0.5)]));
    assert!(r.arrow_hits <= 1, "{r:?}");
    assert!(r.shield_total * 4 <= r.ticks.max(1), "the shield was up too long: {r:?}");
}

/// A zombie already at arm's length gets a swing and the bot steps away in the same tick.
#[test]
fn swing_and_step_away_in_one_tick() {
    let r = survived("zombie at arm's length", open(STONE, &[(ZOMBIE, 2.0, 0.5)]));
    assert!(r.moving_swings >= 1 && r.kills == 1, "{r:?}");
}

/// Skeletons ringed around the bot at all sides, diagonals and different distances.
const SKY: &[(i32, f64, f64)] = &[
    (SKELETON, 11.5, 0.5), (SKELETON, -9.5, 2.5), (SKELETON, 1.5, 13.5),
    (SKELETON, 0.5, -10.5), (SKELETON, 8.5, 9.5), (SKELETON, -8.5, -8.5),
];

/// Damage taken in a surround scenario is pinned: at most `cap` health, and alive.
fn pin(name: &str, mobs: &'static [(i32, f64, f64)], cap: f64) {
    let r = run(name, open(IRON, mobs));
    assert!(r.end != End::Died && r.taken <= cap, "{name}: cap {cap}: {r:?}");
}

const CREEPER_RING: &[(i32, f64, f64)] = &[(CREEPER, 5.5, 0.5), SKY[1], SKY[2], SKY[3]];
const ZOMBIE_RING: &[(i32, f64, f64)] = &[(ZOMBIE, 7.5, 1.5), (ZOMBIE, -6.5, -2.5), SKY[0], SKY[1], SKY[2], SKY[3], SKY[4]];
const MIXED_RING: &[(i32, f64, f64)] =
    &[(ZOMBIE, 7.5, 1.5), (ZOMBIE, -6.5, -2.5), (ZOMBIE, 2.5, 8.5), (SPIDER, -7.5, 5.5), (SPIDER, 6.5, -6.5), SKY[0], SKY[3]];

#[test]
fn four_skeletons_around() {
    pin("ring 4 skeletons", &SKY[..4], -1.0);
}

#[test]
fn five_skeletons_around() {
    pin("ring 5 skeletons", &SKY[..5], -1.0);
}

#[test]
fn six_skeletons_around() {
    pin("ring 6 skeletons", SKY, -1.0);
}

#[test]
fn three_skeletons_and_a_creeper() {
    pin("3 skeletons + creeper", CREEPER_RING, -1.0);
}

#[test]
fn five_skeletons_and_two_zombies() {
    pin("5 skeletons + 2 zombies", ZOMBIE_RING, -1.0);
}

#[test]
fn three_zombies_two_spiders_two_skeletons() {
    pin("3 zombies + 2 spiders + 2 skeletons", MIXED_RING, -1.0);
}

/// A zombie already at arm's length gets a swing and the bot steps away in the same tick.
#[test]
fn swing_and_step_away_in_one_tick() {
    let r = survived("zombie at arm's length", open(STONE, &[(ZOMBIE, 2.0, 0.5)]));
    assert!(r.moving_swings >= 1 && r.kills == 1, "{r:?}");
}

/// Skeletons ringed around the bot at all sides, diagonals and different distances.
const SKY: &[(i32, f64, f64)] = &[
    (SKELETON, 11.5, 0.5), (SKELETON, -9.5, 2.5), (SKELETON, 1.5, 13.5),
    (SKELETON, 0.5, -10.5), (SKELETON, 8.5, 9.5), (SKELETON, -8.5, -8.5),
];

fn report(name: &str, mobs: &'static [(i32, f64, f64)]) {
    let r = run(name, open(IRON, mobs));
    println!("DAMAGE {name}: taken {:.1} arrows {} kills {} end {:?}", r.taken, r.arrow_hits, r.kills, r.end);
}

#[test]
fn skeletons_all_around() {
    report("ring 4 skeletons", &SKY[..4]);
    report("ring 5 skeletons", &SKY[..5]);
    report("ring 6 skeletons", SKY);
}

#[test]
fn skeleton_ring_with_a_creeper() {
    const M: &[(i32, f64, f64)] = &[(CREEPER, 5.5, 0.5), SKY[1], SKY[2], SKY[3]];
    report("3 skeletons + creeper", M);
}

#[test]
fn skeleton_ring_with_zombies() {
    const M: &[(i32, f64, f64)] = &[(ZOMBIE, 7.5, 1.5), (ZOMBIE, -6.5, -2.5), SKY[0], SKY[1], SKY[2], SKY[3], SKY[4]];
    report("5 skeletons + 2 zombies", M);
    const N: &[(i32, f64, f64)] = &[(ZOMBIE, 7.5, 1.5), (ZOMBIE, -6.5, -2.5), (ZOMBIE, 2.5, 8.5), (SPIDER, -7.5, 5.5), (SPIDER, 6.5, -6.5), SKY[0], SKY[3]];
    report("3 zombies + 2 spiders + 2 skeletons", N);
}
