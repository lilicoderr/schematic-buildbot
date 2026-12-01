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
        let c = Camp { health, rods, in_fire: false, shield: true, has_food: food > 0, arrows, swing_ready: swing >= CHARGE, incoming, hold_shield: shield > 0 && shield < 8, cooling: false, hide_cooling: false, idle: false, blazes: views };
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
    Report { rods, kills, health, recoveries, died: health <= 0.0, ticks: tick }
}

/// The fortress spawner of a pile-up (its block centre; the bot stands at the origin).
const SPAWNER: (f64, f64) = (14.5, 0.5);
/// Arrows the kit carries (the harness gives 64).
const ARROWS: i32 = 64;
/// 1.21.1 BaseSpawner: one attempt every 200 ticks (the fast end here); it spawns while fewer
/// than 6 blazes stand in its 9x9 box (the block inflated by 4). Blazes outside it do not count.
const SPAWN_EVERY: i32 = 200;
const SPAWN_CAP: usize = 6;
const BOX: f64 = 4.5;
/// Quiet for this long (a hit, a kill or a bot health loss resets it): the blazes count as idle.
const IDLE_TICKS: u32 = 240;
/// A walk out of the cover lasts this long.
const ADVANCE_TICKS: u32 = 60;
/// A retreat behind a sealed door lasts this long (the sealed cover hides the bot from every blaze).
const HIDE_TICKS: u32 = 60;
/// Ticks after a retreat before the next one (the live driver's cooldown).
const HIDE_COOLDOWN: u32 = 400;

fn in_spawner_box(x: f64, z: f64) -> bool {
    (x - SPAWNER.0).abs() <= BOX && (z - SPAWNER.1).abs() <= BOX
}

/// Through the cover's one-block door only a narrow cone of the box sees the bot.
fn cone(b: &Blaze) -> bool {
    b.x > 1.0 && b.z.abs() <= 0.12 * b.x
}

/// The mouth of the door (just outside the sword's reach from the stand, where a queue hangs),
/// the speed a blaze hunts the bot at per tick, and the gap a blaze keeps from the one ahead of
/// it in the queue.
const DOOR: (f64, f64) = (2.8, 0.0);
const DRIFT: f64 = 0.1;
const QUEUE_GAP: f64 = 0.9;

fn door_gap(b: &Blaze) -> f64 {
    (b.x - DOOR.0).hypot(b.z - DOOR.1)
}

/// A fortress spawner pile-up: blazes spawn into the spawner's box and hang there (10 to 19
/// blocks out) and volley at the bot in cover. `food` is the number of meals carried (each heals
/// 6 points in 32 ticks). Returns the rods, kills, health left and whether the bot died.
pub fn pile_up(limit: u32, food: i32) -> Report {
    let mut blazes: Vec<(Blaze, usize)> = Vec::new();
    let mut spawned = 0usize;
    let (mut health, mut rods, mut kills, mut tick) = (20.0f32, 0u32, 0u32, 0u32);
    let (mut shield, mut swing, mut draw, mut eating, mut food, mut arrows) = (0, 100, 0, 0, food, ARROWS);
    let (mut recoveries, mut recovering, mut last_event) = (0u32, false, 0u32);
    let (mut out_until, mut advance_after, mut sealed_until, mut hide_after) = (0u32, 0u32, 0u32, 0u32);
    while tick < limit && rods < RODS_WANTED {
        tick += 1;
        if tick as i32 % SPAWN_EVERY == 0 && blazes.iter().filter(|(b, _)| in_spawner_box(b.x, b.z)).count() < SPAWN_CAP {
            let (dx, dz) = (((spawned * 5) % 9) as f64 - 4.0, ((spawned * 7) % 9) as f64 - 4.0);
            let t = (spawned as i32 * 33) % CYCLE;
            blazes.push((Blaze { x: SPAWNER.0 + dx, z: SPAWNER.1 + dz, hp: 20.0, t }, spawned));
            spawned += 1;
        }
        // a walk out of the cover: every blaze has a line on the bot; a sealed door: none does
        let outside = tick < out_until;
        let sealed = tick < sealed_until;
        let seen = |b: &Blaze| !sealed && (cone(b) || outside);
        let views: Vec<BlazeView> = blazes
            .iter()
            .map(|(b, _)| BlazeView { distance: b.x.hypot(b.z), sees_me: seen(b), volley: b.volley() && seen(b), eye_dist: (b.x.hypot(b.z) - 0.4).max(0.0), dy: 0.0, health: b.hp, line: seen(b) })
            .collect();
        let incoming = views.iter().any(|v| v.volley);
        let idle = tick - last_event >= IDLE_TICKS;
        let c = Camp { health, rods, in_fire: false, shield: true, has_food: food > 0, arrows, swing_ready: swing >= CHARGE, incoming, hold_shield: shield > 0 && shield < 8, cooling: tick < advance_after, hide_cooling: tick < hide_after, idle, blazes: views };
        let act = decide(&c);
        if act == Act::Recover && !recovering {
            (recovering, recoveries) = (true, recoveries + 1);
        }
        if recovering {
            // sealed in: nothing reaches the bot until it is back at the resume health
            recovering = health < RESUME_HEALTH;
            eating += 1;
            if eating >= 32 && food > 0 {
                (eating, food) = (0, food - 1);
                health = (health + 6.0).min(20.0);
            }
            health = (health + 0.0125).min(20.0);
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
            Act::Eat if eating >= 32 && food > 0 => {
                (eating, food) = (0, food - 1);
                health = (health + 6.0).min(20.0);
            }
            // a walk out of the cover: the blazes see the bot for a while, then it is back
            Act::Advance(_) => {
                (out_until, advance_after) = (tick + ADVANCE_TICKS, tick + ADVANCE_TICKS);
            }
            // a retreat: the door is sealed and no blaze sees the bot for a while
            Act::Hide => {
                (sealed_until, hide_after) = (tick + HIDE_TICKS, tick + HIDE_COOLDOWN);
            }
            _ => {}
        }
        for (b, _) in blazes.iter_mut() {
            b.t = (b.t + 1) % CYCLE;
        }
        // a blaze without a line on the bot hunts it: it drifts toward the door's mouth and queues
        // behind the blaze already there, so one at a time is in the opening's line
        let mut order: Vec<usize> = (0..blazes.len()).collect();
        order.sort_by(|&a, &b| door_gap(&blazes[a].0).total_cmp(&door_gap(&blazes[b].0)));
        for i in order {
            if seen(&blazes[i].0) {
                continue;
            }
            let (x, z) = (blazes[i].0.x, blazes[i].0.z);
            let d = door_gap(&blazes[i].0);
            if d < 1e-6 {
                continue;
            }
            let step = d.min(DRIFT);
            let (nx, nz) = (x + (DOOR.0 - x) / d * step, z + (DOOR.1 - z) / d * step);
            let blocked = blazes.iter().enumerate().any(|(j, (o, _))| j != i && (o.x - nx).hypot(o.z - nz) < QUEUE_GAP);
            if !blocked {
                (blazes[i].0.x, blazes[i].0.z) = (nx, nz);
            }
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
        health = (health + 0.0125).min(20.0);
        if health <= 0.0 {
            break;
        }
    }
    Report { rods, kills, health, recoveries, died: health <= 0.0, ticks: tick }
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

    #[test]
    fn a_pile_up_at_the_spawner_is_fought_to_seven_rods_and_not_waited_out() {
        // live stage 3a (0 of 3 runs): blazes refill the spawner's box (six at a time) and hang
        // 10 to 19 blocks out, mostly out of line from the door; the bot must cut them down
        // through the door and keep the rods coming, not wait or walk out into the crowd
        let r = pile_up(30000, 4);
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
