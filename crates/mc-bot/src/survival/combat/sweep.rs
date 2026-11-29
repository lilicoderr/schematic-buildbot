//! The same scenario over many seeds (jittered mobs, bow timing, arrow damage), counted by
//! how it ended. These rates describe the simulation only; they are no live proof.

use super::field::standable;
use super::sim::{End, Sim};
use super::sim_world::Rng;
use crate::nav::feet_cell;
use crate::world::Vec3;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const SEEDS: u64 = 40;
const TICKS: u32 = 1200;
/// A scenario that has not finished by then fails (nextest kills it at 180 s anyway).
const DEADLINE: Duration = Duration::from_secs(160);

#[derive(Debug, Default)]
pub struct Tally {
    /// Every mob dealt with.
    pub won: u64,
    /// Alive and out of the fight with mobs left.
    pub fled: u64,
    pub walled: u64,
    /// Alive, still in the fight when time ran out.
    pub engaged: u64,
    pub died: u64,
    pub lava: u64,
    pub water: u64,
    pub fall_damage: f64,
    pub led_to_player: u64,
    pub died_seeds: Vec<u64>,
    health: f64,
}

/// Move each mob and its first shot a little, differently for every seed.
fn jitter(sim: &mut Sim, seed: u64) {
    let mut rng = Rng::new(seed);
    let grid = sim.grid.clone();
    let later = sim.waves.iter_mut().flat_map(|w| w.1.iter_mut());
    for a in sim.mobs.iter_mut().chain(later) {
        let p = a.mob.pos;
        let to = Vec3::new(p.x + rng.between(-1.5, 1.5), p.y, p.z + rng.between(-1.5, 1.5));
        if standable(&grid, feet_cell(to)) {
            a.mob.pos = to;
        }
        a.cooldown = (rng.unit() * 20.0) as i32;
    }
    sim.rng = Rng::new(seed ^ 0xA5A5);
}

fn tally(name: &str, make: &dyn Fn() -> Sim) -> Tally {
    let start = Instant::now();
    let mut t = Tally::default();
    for seed in 1..=SEEDS {
        assert!(start.elapsed() < DEADLINE, "{name}: out of time at seed {seed}");
        let mut sim = make();
        jitter(&mut sim, seed);
        let r = sim.run(TICKS);
        match r.end {
            End::Died => {
                t.died += 1;
                t.died_seeds.push(seed);
            }
            End::Walled => t.walled += 1,
            End::TimeUp => t.engaged += 1,
            End::Won if r.left > 0 => t.fled += 1,
            End::Won => t.won += 1,
        }
        t.health += r.health;
        t.lava += u64::from(r.world.lava_entries > 0);
        t.water += u64::from(r.world.water_entries > 0);
        t.fall_damage += r.world.fall_damage;
        t.led_to_player += u64::from(r.led_to_player);
    }
    println!(
        "SWEEP {name}: of {SEEDS}: won {} fled {} walled {} engaged {} died {} | mean health {:.1}, lava runs {}, water runs {}, fall damage {:.0}, led ticks {} | died seeds {:?} | {:.0}s",
        t.won, t.fled, t.walled, t.engaged, t.died, t.health / SEEDS as f64, t.lava, t.water, t.fall_damage, t.led_to_player, t.died_seeds, start.elapsed().as_secs_f64()
    );
    t
}

/// Run in its own thread so that a hang fails the test instead of stalling the suite.
pub fn sweep(name: &'static str, make: impl Fn() -> Sim + Send + 'static) -> Tally {
    let (send, receive) = mpsc::channel();
    let worker = std::thread::spawn(move || send.send(tally(name, &make)));
    match receive.recv_timeout(DEADLINE + Duration::from_secs(5)) {
        Ok(t) => t,
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("{name}: the sweep hung"),
        Err(_) => std::panic::resume_unwind(worker.join().expect_err("the worker panicked")),
    }
}
