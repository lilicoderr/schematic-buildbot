//! The arbiter: the numbers (pure) and who holds the body on the mock world.

use super::*;
use crate::survival::run::mock::Mock;
use crate::survival::run::{Run, State};

fn calm() -> Facts {
    Facts { hazard: false, health: 20.0, hunger: 20, armor: 0, threat: Threat { sword_damage: 1.0, ..Threat::default() }, night: false, blocks: 0, avoid: false, close: false }
}

fn with(f: impl FnOnce(&mut Facts)) -> Facts {
    let mut facts = calm();
    f(&mut facts);
    facts
}

fn zombies(n: u32) -> impl FnOnce(&mut Facts) {
    move |f| {
        f.threat.hostiles = n;
        f.threat.nearest = Some((3, 64, 0));
    }
}

#[test]
fn capacity_follows_the_altoclef_formula() {
    assert_eq!(capacity(0, 1.0), 2);
    assert_eq!(capacity(10, 5.0), 7);
    assert_eq!(capacity(20, 7.0), 11);
}

#[test]
fn the_capacity_boundary_splits_fight_and_flee() {
    assert_eq!(pick(&with(zombies(1))).0, Duty::Fight, "fists, capacity 2 > 1");
    // owner's fight rule: close hostiles are fought (the capacity matters only above five)
    assert_eq!(pick(&with(zombies(2))).0, Duty::Fight, "two close zombies: fought");
    let armed = with(|f| {
        zombies(4)(f);
        (f.armor, f.threat.sword_damage) = (10, 5.0);
    });
    assert_eq!(pick(&armed).0, Duty::Fight, "capacity 7 > 4");
}

#[test]
fn nothing_around_leaves_the_task_alone() {
    assert_eq!(pick(&calm()), (Duty::Task, 0));
}

#[test]
fn a_hazard_beats_every_other_duty() {
    let all = with(|f| {
        f.hazard = true;
        f.hunger = 3;
        f.health = 2.0;
        f.threat = Threat { hostiles: 3, creeper: true, fuse: 1.0, aimed: true, wither: true, ..f.threat };
    });
    assert_eq!(pick(&all), (Duty::Hazard, 100));
}

#[test]
fn a_fused_creeper_beats_a_meal_and_an_idle_one_does_not() {
    let fused = with(|f| (f.hunger, f.threat.creeper, f.threat.fuse) = (5, true, 0.6));
    assert_eq!(pick(&fused), (Duty::Creeper, 80));
    let idle = with(|f| (f.hunger, f.threat.creeper) = (5, true));
    assert_eq!(pick(&idle).0, Duty::Eat);
}

#[test]
fn an_aimed_skeleton_beats_a_meal_with_the_shield() {
    let f = with(|f| {
        f.hunger = 5;
        zombies(1)(f);
        f.threat.aimed = true;
    });
    assert_eq!(pick(&f), (Duty::Block, 65));
}

#[test]
fn a_mob_hitting_during_a_stationary_task_beats_the_task() {
    // chopping logs or waiting at the furnace is Duty::Task (0): a zombie in reach and an aimed
    // skeleton both take the body before it, so the bot defends and the task resumes after
    let zombie = with(zombies(1));
    assert_ne!(pick(&zombie).0, Duty::Task, "{:?}", pick(&zombie));
    assert!(pick(&zombie).1 > 0);
    let aimed = with(|f| {
        zombies(1)(f);
        f.threat.aimed = true;
    });
    assert_eq!(pick(&aimed), (Duty::Block, 65));
    // nothing around: the task keeps the body
    assert_eq!(pick(&calm()).0, Duty::Task);
}

#[test]
fn low_health_with_zombies_is_danger_even_when_strong_enough() {
    let f = with(|f| {
        zombies(2)(f);
        (f.health, f.armor, f.threat.sword_damage) = (4.0, 0, 5.0);
    });
    assert_eq!(capacity(0, 5.0), 5);
    assert_eq!(pick(&f), (Duty::Danger, 70));
    let healthy = with(|f| {
        zombies(2)(f);
        f.threat.sword_damage = 5.0;
    });
    assert_eq!(pick(&healthy).0, Duty::Fight);
}

#[test]
fn a_dying_starving_bot_runs_instead_of_eating() {
    let f = with(|f| {
        zombies(1)(f);
        (f.health, f.hunger) = (2.0, 2);
    });
    assert_eq!(pick(&f).0, Duty::Danger);
}

#[test]
fn a_hungry_bot_alone_eats() {
    assert_eq!(pick(&with(|f| f.hunger = 10)), (Duty::Eat, 55));
    assert_eq!(pick(&with(|f| (f.health, f.hunger) = (10.0, 18))).0, Duty::Eat, "hurt and not full");
}

/// Counts what the combat guard under the arbiter is asked.
#[derive(Default)]
struct Spy {
    asked: u32,
}

impl Guard<Mock> for Spy {
    fn watch(&mut self, _: &mut Mock) -> Res<bool> {
        self.asked += 1;
        Ok(false)
    }
}

fn flat(p: BlockPos) -> &'static str {
    if p.y >= 64 { "air" } else { "stone" }
}

fn beside_lava(p: BlockPos) -> &'static str {
    if (p.x, p.y, p.z) == (1, 64, 0) { "lava" } else { flat(p) }
}

fn watched(mock: &mut Mock) -> (Arbiter<Spy>, bool) {
    let mut a = Arbiter::new(Spy::default());
    let moved = a.watch(mock).unwrap();
    (a, moved)
}

#[test]
fn lava_next_to_a_dig_target_pulls_the_bot_back_before_anything_else() {
    let mut mock = Mock::new(beside_lava);
    (mock.hunger, mock.meals) = (5, 2);
    let (a, moved) = watched(&mut mock);
    assert!(moved);
    assert_eq!(a.last, Duty::Hazard);
    assert_ne!(mock.feet, (0, 64, 0));
    assert!(!hazard_at(&mock, mock.feet), "ended where no lava touches it");
    assert_eq!((a.inner.asked, mock.meals), (0, 2), "no fight, no meal while next to lava");
}

#[test]
fn a_skeleton_aiming_during_a_meal_gets_the_shield_not_the_food() {
    let mut mock = Mock::new(flat);
    (mock.hunger, mock.meals) = (5, 2);
    mock.threat = Threat { hostiles: 1, aimed: true, nearest: Some((9, 64, 0)), sword_damage: 1.0, ..Threat::default() };
    let (a, moved) = watched(&mut mock);
    assert!(!moved);
    assert_eq!((a.last, a.inner.asked, mock.meals), (Duty::Block, 1, 2));
    assert!(!Guard::<Mock>::allows_eating(&a), "the loop's own meal is held back too");
}

#[test]
fn a_creeper_fuse_during_mining_holds_the_body_above_the_meal() {
    let mut mock = Mock::new(flat);
    (mock.hunger, mock.meals) = (5, 2);
    mock.threat = Threat { creeper: true, fuse: 0.5, sword_damage: 1.0, ..Threat::default() };
    let (a, _) = watched(&mut mock);
    assert_eq!((a.last, a.inner.asked, mock.meals), (Duty::Creeper, 1, 2));
}

#[test]
fn a_safe_hungry_bot_eats_and_the_guard_is_still_asked() {
    let mut mock = Mock::new(flat);
    (mock.hunger, mock.meals) = (5, 2);
    let (a, _) = watched(&mut mock);
    assert_eq!((a.last, a.inner.asked, mock.meals, mock.hunger), (Duty::Eat, 1, 1, 11));
}

#[test]
fn low_health_with_zombies_runs_away_then_hands_back_to_the_fight() {
    let mut mock = Mock::new(flat);
    mock.health = 4.0;
    mock.threat = Threat { hostiles: 2, nearest: Some((3, 64, 0)), sword_damage: 5.0, ..Threat::default() };
    let mut a = Arbiter::new(Spy::default());
    assert!(a.watch(&mut mock).unwrap());
    assert_eq!(a.last, Duty::Danger);
    assert!(mock.feet.0 < -3, "ran from the zombies at x 3: {:?}", mock.feet);
    assert_eq!(a.inner.asked, 0);
    for _ in 0..FLEE_TICKS {
        a.watch(&mut mock).unwrap();
    }
    assert_eq!(a.inner.asked, 1, "a mob that keeps up is fought after {FLEE_TICKS} ticks");
}

#[test]
fn the_loop_skips_its_own_meal_while_a_higher_duty_holds_and_logs_the_duty() {
    let mut mock = Mock::new(flat);
    (mock.hunger, mock.meals) = (5, 2);
    mock.threat = Threat { hostiles: 1, aimed: true, nearest: Some((9, 64, 0)), sword_damage: 1.0, ..Threat::default() };
    let mut run = Run::new(mock, State::default());
    run.guard = Box::new(Arbiter::new(Spy::default()));
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = lines.clone();
    run.log = Box::new(move |l| sink.borrow_mut().push(l.to_string()));
    run.upkeep().unwrap();
    assert_eq!((run.body.meals, run.body.hunger), (2, 5));
    assert!(lines.borrow().iter().any(|l| l.contains("duty Block")), "{:?}", lines.borrow());
}

#[test]
fn at_night_with_a_stone_sword_and_no_armor_two_zombies_mean_shelter_not_a_cycle() {
    let f = with(|f| {
        zombies(2)(f);
        (f.night, f.blocks, f.threat.sword_damage) = (true, 12, 5.0);
    });
    // owner's fight rule: no walling in, even unarmored at night
    assert_eq!(pick(&f).0, Duty::Fight, "two close zombies at night: fought");
    let by_day = with(|f| {
        zombies(2)(f);
        (f.blocks, f.threat.sword_damage) = (12, 5.0);
    });
    assert_eq!(pick(&by_day).0, Duty::Fight);
    let no_blocks = with(|f| {
        zombies(3)(f);
        f.night = true;
    });
    assert_eq!(pick(&no_blocks).0, Duty::Fight, "three close zombies: fought (no wall needed)");
    let hazard = with(|f| {
        zombies(2)(f);
        (f.night, f.blocks, f.hazard) = (true, 12, true);
    });
    assert_eq!(pick(&hazard).0, Duty::Hazard);
}

#[test]
fn a_night_attack_is_fought_and_the_bot_does_not_run() {
    let mut mock = Mock::new(flat);
    mock.time = Some(15_000);
    mock.inv.add("cobblestone", 20, None);
    mock.threat = Threat { hostiles: 2, nearest: Some((3, 64, 0)), sword_damage: 5.0, ..Threat::default() };
    let mut a = Arbiter::new(Spy::default());
    // owner's fight rule: two close hostiles at night are fought where the bot stands (the fight code
    // is asked; the bot does not wall itself in and does not run)
    a.watch(&mut mock).unwrap();
    assert_eq!(a.last, Duty::Fight);
    assert_eq!(a.inner.asked, 1, "the fight code is asked");
    assert_eq!(mock.feet, (0, 64, 0), "did not run");
}

/// Owner's policy (fight rule): a hostile close (within reach, or a skeleton aiming) is fought
/// head-on: no flight, no shelter, no keep-away at health above 6. Creepers keep their own rule.
#[test]
fn a_close_hostile_is_fought_head_on_not_fled_or_walled_in() {
    use super::{pick, Duty, Facts, Threat};
    let close = Facts {
        hazard: false,
        health: 20.0,
        hunger: 20,
        armor: 0,
        threat: Threat { hostiles: 1, sword_damage: 4.0, ..Threat::default() },
        night: true,
        blocks: 10,
        avoid: true,
        close: true,
    };
    assert_eq!(pick(&close).0, Duty::Fight, "one zombie at night, no armour: fight it");
    let aimed = Facts { threat: Threat { aimed: true, sword_damage: 4.0, ..Threat::default() }, ..close };
    assert_eq!(pick(&aimed).0, Duty::Fight, "an aiming skeleton is fought too");
    // the exceptions: health at 6 or less is the old rule (eat and get away first)
    let hurt = Facts { health: 5.0, ..close };
    assert_ne!(pick(&hurt).0, Duty::Fight, "health 6 or less: regain first");
    let creeper = Facts { threat: Threat { creeper: true, fuse: 0.5, sword_damage: 4.0, ..Threat::default() }, ..close };
    assert_eq!(pick(&creeper).0, Duty::Creeper, "a lit creeper keeps its own rule");
}
