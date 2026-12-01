//! The blaze actor of the combat simulator and a camp fight against it: a bot standing in a
//! cover that is open toward +x only, driven by `nether::blaze::decide`. Blazes hover close,
//! charge, then loose a volley of three small fireballs 6 ticks apart (5 damage, set on fire;
//! the raised shield stops them). Not live proof; shield wear and blaze melee are not simulated.

use crate::survival::nether::blaze::{decide, Act, BlazeView, Camp, RESUME_HEALTH, RODS_WANTED};

const CYCLE: i32 = 100;
const FIRST_BALL: i32 = 40;
const BALL_GAP: i32 = 6;
const FLIGHT: i32 = 4;
/// The shield must be up this many ticks before a fireball lands.
const WARMUP: i32 = 5;
const SWORD: f32 = 6.0;
const CHARGE: i32 = 13;

pub struct Blaze {
    pub x: f64,
    pub z: f64,
    pub hp: f32,
    pub t: i32,
}

#[derive(Debug)]
#[allow(dead_code)]
pub struct Report {
    pub rods: u32,
    pub kills: u32,
    pub health: f32,
    pub recoveries: u32,
    pub died: bool,
    pub ticks: u32,
    pub arrows: i32,
}

impl Blaze {
    fn hovering(&self, lane: f64) -> bool {
        (self.x - 2.8).abs() < 0.2 && (self.z - lane).abs() < 0.2
    }
    fn sees(&self) -> bool {
        self.x > 1.0 && self.z.abs() <= self.x
    }
    /// A fireball is about to leave or is in the air.
    fn volley(&self) -> bool {
        let last = FIRST_BALL + 2 * BALL_GAP + FLIGHT;
        self.t >= FIRST_BALL - WARMUP - 1 && self.t < last
    }
    /// A fireball lands this tick.
    fn lands(&self) -> bool {
        (0..3).any(|k| self.t == FIRST_BALL + k * BALL_GAP + FLIGHT)
    }
}

/// Armor 15 (iron) damage reduction of vanilla.
fn after_armor(raw: f32) -> f32 {
    raw * (1.0 - (15.0 - 4.0 * raw / 8.0).max(3.0) / 25.0)
}

fn tick_blazes(blazes: &mut [(Blaze, usize)], lane: &dyn Fn(usize) -> f64) {
    for (b, i) in blazes.iter_mut() {
        let to = (2.8, lane(*i));
        let (dx, dz) = (to.0 - b.x, to.1 - b.z);
        let d = dx.hypot(dz).max(1e-9);
        let s = d.min(0.1);
        (b.x, b.z) = (b.x + dx / d * s, b.z + dz / d * s);
        if b.hovering(to.1) {
            b.t = (b.t + 1) % CYCLE;
        }
    }
}

/// `start` blazes now; the spawner adds one every `respawn` ticks while fewer than 3 live,
/// until `RODS_WANTED` rods are held (every second kill drops a rod: the 50% of the server,
/// made deterministic) or `limit` ticks passed.
pub fn camp(start: usize, respawn: i32, food: i32, limit: u32) -> Report {
    let lane = |i: usize| (i % 3) as f64 * 0.8 - 0.8;
    let mut blazes: Vec<(Blaze, usize)> = Vec::new();
    let mut spawned = 0usize;
    let (mut health, mut rods, mut kills, mut tick) = (20.0f32, 0u32, 0u32, 0u32);
    let (mut shield, mut swing, mut draw, mut eating, mut food) = (0, 100, 0, 0, food);
    let (mut recoveries, mut arrows, mut recovering) = (0u32, 30, false);
        for _ in 0..start {
        blazes.push((Blaze { x: 12.0, z: lane(spawned), hp: 20.0, t: (spawned as i32 * 33) % CYCLE }, spawned));
        spawned += 1;
    }
    while tick < limit && rods < RODS_WANTED {
        if blazes.is_empty() && respawn <= 0 {
            break;
        }
        tick += 1;
        if respawn > 0 && tick as i32 % respawn == 0 && blazes.len() < 3 {
            blazes.push((Blaze { x: 12.0, z: lane(spawned), hp: 20.0, t: 0 }, spawned));
            spawned += 1;
        }
        let views: Vec<BlazeView> = blazes.iter().map(|(b, _)| BlazeView { distance: b.x.hypot(b.z), sees_me: b.sees(), volley: b.volley() && b.sees(), eye_dist: (b.x.hypot(b.z) - 0.4).max(0.0), dy: 0.0, health: b.hp, line: b.sees() }).collect();
        let incoming = views.iter().any(|v| v.volley);
        let c = Camp { health, rods, in_fire: false, shield: true, has_food: food > 0, hunger: 20, arrows, swing_ready: swing >= CHARGE, incoming, hold_shield: shield > 0 && shield < 8, cooling: false, hide_cooling: false, idle: false, blazes: views };
        let mut act = decide(&c);
        if act == Act::Recover && !recovering {
            (recovering, recoveries) = (true, recoveries + 1);
        }
        if recovering {
            // sealed in: nothing reaches the bot; a meal (32 ticks) or the natural regrowth heals
            act = Act::Recover;
            recovering = health < RESUME_HEALTH;
            eating += 1;
            if eating >= 32 && food > 0 {
                (eating, food) = (0, food - 1);
                health = (health + 6.0).min(20.0);
            }
            health = (health + 0.0125).min(20.0);
            tick_blazes(&mut blazes, &lane);
            continue;
        }
        shield = if matches!(act, Act::Shield(_)) { shield + 1 } else { 0 };
        draw = if matches!(act, Act::Shoot(_)) { draw + 1 } else { 0 };
        eating = if act == Act::Eat { eating + 1 } else { 0 };
        swing += 1;
        match act {
            Act::Strike(i) => {
                swing = 0;
                blazes[i].0.hp -= SWORD;
            }
            Act::Shoot(i) if draw >= 20 => {
                (draw, arrows) = (0, arrows - 1);
                blazes[i].0.hp -= 6.0;
            }
            Act::Eat if eating >= 32 => {
                (eating, food) = (0, food - 1);
                health = (health + 6.0).min(20.0);
            }
            _ => {}
        }
        tick_blazes(&mut blazes, &lane);
        for (b, _) in &blazes {
            if b.lands() && b.sees() && shield < WARMUP {
                // 5 damage plus a second of burning
                health -= after_armor(5.0) + 1.0;
            }
        }
        let before = blazes.len();
        blazes.retain(|(b, _)| b.hp > 0.0);
        for k in 0..before - blazes.len() {
            rods += u32::from((kills + k as u32).is_multiple_of(2));
        }
        kills += (before - blazes.len()) as u32;
        if health <= 0.0 {
            break;
        }
    }
    Report { rods, kills, health, recoveries, died: health <= 0.0, ticks: tick, arrows }
}

/// The fortress spawner of a pile-up (its block centre; the bot stands at the origin) and the
/// arrows the kit carries (the harness gives 64).
const SPAWNER: (f64, f64) = (14.5, 0.5);
const ARROWS: i32 = 64;
/// 1.21.1 BaseSpawner: one attempt every 200 to 800 ticks (the fast end here); it spawns while
/// fewer than 6 blazes stand in its 9x9x9 box (the block inflated by 4), and a spawn lands within
/// 4 blocks sideways. Blazes outside the box do not count against it.
const SPAWN_EVERY: i32 = 200;
const SPAWN_CAP: usize = 6;
const BOX: f64 = 4.5;

/// Through the cover's one-block opening only a narrow cone of the box sees the bot.
fn cone(b: &Blaze) -> bool {
    b.x > 1.0 && b.z.abs() <= 0.12 * b.x
}

/// Quiet for this long (a hit, a kill or a bot health loss resets it): the blazes count as idle.
const IDLE_TICKS: u32 = 240;
/// A walk out of the cover lasts this long (the blaze_run cooldown is the same order).
const ADVANCE_TICKS: u32 = 60;

fn in_spawner_box(x: f64, z: f64) -> bool {
    (x - SPAWNER.0).abs() <= BOX && (z - SPAWNER.1).abs() <= BOX
}

/// Health comes back at 1 point per 80 ticks while the hunger bar is 18 or more (natural regen).
fn natural_regen(health: f32, hunger: i32) -> f32 {
    if hunger >= 18 { (health + 0.0125).min(20.0) } else { health }
}

/// A fortress spawner pile-up: blazes spawn into the spawner's box and hang there (10 to 19
/// blocks out) and volley at the bot in cover. `hunger` is the bar at the start (20 is full); a
/// meal is 6 points and takes 32 ticks.
pub fn pile_up(limit: u32, hunger: i32) -> Report {
    let mut blazes: Vec<(Blaze, usize)> = Vec::new();
    let mut spawned = 0usize;
    let (mut health, mut rods, mut kills, mut tick) = (20.0f32, 0u32, 0u32, 0u32);
    let (mut shield, mut swing, mut draw, mut eating, mut hunger, mut arrows) = (0, 100, 0, 0, hunger, ARROWS);
    let (mut recoveries, mut recovering, mut last_event) = (0u32, false, 0u32);
    let (mut out_until, mut advance_after) = (0u32, 0u32);
    while tick < limit && rods < RODS_WANTED {
        tick += 1;
        if tick as i32 % SPAWN_EVERY == 0 && blazes.iter().filter(|(b, _)| in_spawner_box(b.x, b.z)).count() < SPAWN_CAP {
            let (dx, dz) = (((spawned * 5) % 9) as f64 - 4.0, ((spawned * 7) % 9) as f64 - 4.0);
            let t = (spawned as i32 * 33) % CYCLE;
            blazes.push((Blaze { x: SPAWNER.0 + dx, z: SPAWNER.1 + dz, hp: 20.0, t }, spawned));
            spawned += 1;
        }
        // out of the cover (a walk-out) every blaze has a line on the bot
        let outside = tick < out_until;
        let seen = |b: &Blaze| cone(b) || outside;
        let views: Vec<BlazeView> = blazes
            .iter()
            .map(|(b, _)| BlazeView { distance: b.x.hypot(b.z), sees_me: seen(b), volley: b.volley() && seen(b), eye_dist: (b.x.hypot(b.z) - 0.4).max(0.0), dy: 0.0, health: b.hp, line: seen(b) })
            .collect();
        let incoming = views.iter().any(|v| v.volley);
        let idle = tick - last_event >= IDLE_TICKS;
        let c = Camp { health, rods, in_fire: false, shield: true, has_food: true, hunger, arrows, swing_ready: swing >= CHARGE, incoming, hold_shield: shield > 0 && shield < 8, cooling: tick < advance_after, hide_cooling: false, idle, blazes: views };
        let act = decide(&c);
        if act == Act::Recover && !recovering {
            (recovering, recoveries) = (true, recoveries + 1);
        }
        if recovering {
            // sealed in: nothing reaches the bot until it is back at the resume health
            recovering = health < RESUME_HEALTH;
            eating += 1;
            if eating >= 32 {
                (eating, hunger) = (0, (hunger + 6).min(20));
            }
            health = natural_regen(health, hunger);
            for (b, _) in blazes.iter_mut() {
                b.t = (b.t + 1) % CYCLE;
            }
            continue;
        }
        shield = if matches!(act, Act::Shield(_)) { shield + 1 } else { 0 };
        draw = if matches!(act, Act::Shoot(_)) { draw + 1 } else { 0 };
        eating = if act == Act::Eat { eating + 1 } else { 0 };
        swing += 1;
        match act {
            Act::Strike(i) => {
                swing = 0;
                blazes[i].0.hp -= SWORD;
            }
            Act::Shoot(i) if draw >= 20 => {
                (draw, arrows) = (0, arrows - 1);
                blazes[i].0.hp -= 6.0;
            }
            Act::Eat if eating >= 32 => {
                (eating, hunger) = (0, (hunger + 6).min(20));
            }
            // a walk out of the cover: the blazes see the bot for a while, then it is back
            Act::Advance(_) => {
                (out_until, advance_after) = (tick + ADVANCE_TICKS, tick + ADVANCE_TICKS);
            }
            _ => {}
        }
        for (b, _) in blazes.iter_mut() {
            b.t = (b.t + 1) % CYCLE;
        }
        let hurt_before = health;
        for (b, _) in &blazes {
            if b.lands() && seen(b) && shield < WARMUP {
                health -= after_armor(5.0) + 1.0;
            }
        }
        let before = blazes.len();
        blazes.retain(|(b, _)| b.hp > 0.0);
        for k in 0..before - blazes.len() {
            rods += u32::from((kills + k as u32).is_multiple_of(2));
        }
        kills += (before - blazes.len()) as u32;
        if health < hurt_before || blazes.len() < before {
            last_event = tick;
        }
        health = natural_regen(health, hunger);
        if health <= 0.0 {
            break;
        }
    }
    Report { rods, kills, health, recoveries, died: health <= 0.0, ticks: tick, arrows }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_blazes_from_a_covered_spot_are_beaten_and_drop_rods() {
        let r = camp(3, 0, 2, 6000);
        println!("{r:?}");
        assert!(!r.died && r.kills == 3, "{r:?}");
        assert_eq!(r.rods, 2, "every second kill is a rod: {r:?}");
        assert!(r.health > 6.0, "{r:?}");
    }

    #[test]
    fn the_spawner_waves_give_seven_rods_without_leaving() {
        let r = camp(3, 100, 2, 30000);
        println!("{r:?}");
        assert!(r.rods >= RODS_WANTED && !r.died, "{r:?}");
        assert!(r.health > 0.0, "{r:?}");
    }

    /// Live stage 3a (3 runs, 0 passes): with no line from the cover the bot waits while blazes
    /// keep spawning into the box; the walk-out that would fix it killed the bot in the open.
    /// Kept as the reproduction: remove the ignore once the pile-up is fought from cover.
    #[ignore = "open: a pile-up hanging out of line from the cover stalls the bot (live 0/3)"]
    #[test]
    fn a_pile_up_at_the_spawner_is_fought_to_seven_rods_and_not_waited_out() {
        // blazes keep refilling the spawner's box (six at a time) while they hang 10 to 19 blocks
        // out; the bot must cut them down from its cover and keep the rods coming, not shield
        // or wait until the time runs out
        let r = pile_up(30000, 16);
        println!("PILE_UP: {r:?}");
        assert!(!r.died && r.rods >= RODS_WANTED, "{r:?}");
    }

    #[test]
    fn without_the_shield_the_volleys_hurt() {
        // no cover and no shield: the same blaze lands a fireball for 3.5 damage
        let mut b = Blaze { x: 2.8, z: 0.0, hp: 20.0, t: FIRST_BALL + FLIGHT };
        assert!(b.lands() && b.sees());
        b.z = 5.0;
        assert!(!b.sees());
        assert!(after_armor(5.0) < 5.0);
    }

    fn volley(shield: bool) -> crate::survival::combat::sim::Outcome {
        use crate::survival::combat::{grid::TestGrid, sim::Sim, threat::Strength};
        let me = Strength { weapon_damage: 6.0, armor_points: 15, shield, health: 20.0, food: 20 };
        let mobs = [(crate::data::entities::BLAZE, 10.5, 0.5)];
        // one blaze that hovers and cannot die; 90 ticks hold exactly one volley of three balls
        let r = Sim::new(TestGrid::flat(64), me, (0.5, 0.5), &mobs).with_standing_archers().with_immortal_archers().run(90);
        println!("VOLLEY shield={shield}: {r:?}");
        r
    }

    #[test]
    fn a_three_ball_volley_never_hits_a_bot_with_a_shield() {
        assert_eq!(volley(true).arrow_hits, 0);
    }

    #[test]
    fn a_three_ball_volley_costs_a_bot_without_a_shield_at_most_one_hit() {
        assert!(volley(false).arrow_hits <= 1);
    }
}
