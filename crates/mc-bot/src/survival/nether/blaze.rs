//! Farming blaze rods at a fortress spawner (roadmap stage 3a): where to stand, what to build
//! around the stand, what to do each tick, and when to stay away from wither skeletons.
//! Pure. Blaze: 20 health, three small fireballs per volley (5 damage, set on fire, a shield
//! stops them), rods drop with 50% chance (looting is not used). **Not live-tested.**

use super::world::{open, View};
use crate::world::BlockPos;

pub const RODS_WANTED: u32 = 7;
/// Below this health the bot seals the stand and rests in cover.
pub const RETREAT_HEALTH: f32 = 12.0;
/// Health at which it unseals and fights on.
pub const RESUME_HEALTH: f32 = 16.0;
/// Seconds after a volley when the next one is expected: the shield goes up before it starts.
pub const VOLLEY_GAP_SECS: f64 = 2.5;
/// Between waves it eats at or below this health.
pub const EAT_HEALTH: f32 = 14.0;
/// Close enough for the sword.
pub const MELEE_RANGE: f64 = 3.0;
/// Blazes this close get the shield between sword swings.
const CLOSE: f64 = 4.0;
/// Blazes that keep out of reach and out of fire are walked up to when closer than this.
pub const ADVANCE_RANGE: f64 = 12.0;
/// Seconds without a hit, a kill or a volley before the bot goes out to them.
pub const IDLE_SECS: f64 = 12.0;

fn is_fire(name: &str) -> bool {
    matches!(name, "fire" | "soul_fire" | "lava" | "magma_block")
}

/// Lava or fire within `r` blocks sideways of `p`, at the feet or the floor level.
fn fire_near(v: &dyn View, p: BlockPos, r: i32) -> bool {
    (-r..=r).any(|dx| (-r..=r).any(|dz| (-1..=1).any(|dy| v.block(BlockPos::new(p.x + dx, p.y + dy, p.z + dz)).is_some_and(is_fire))))
}

/// A stand-able cell: solid floor, two open cells, no fire, and no soul sand near lava.
pub fn good_stand(v: &dyn View, feet: BlockPos) -> bool {
    let floor = BlockPos::new(feet.x, feet.y - 1, feet.z);
    let Some(under) = v.block(floor) else { return false };
    let solid = !is_fire(under) && !open(v, floor) && under != "water";
    let room = open(v, feet) && open(v, BlockPos::new(feet.x, feet.y + 1, feet.z));
    let soul_by_lava = matches!(under, "soul_sand" | "soul_soil") && fire_near(v, feet, 3);
    solid && room && !soul_by_lava && !fire_near(v, feet, 2)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub feet: BlockPos,
    /// The side the blazes may come from (unit step toward the spawner).
    pub open: (i32, i32),
}

/// The stand near a spawner: 4 to 8 blocks away, as close to 6 as possible, open toward it.
pub fn choose_spot(v: &dyn View, spawner: BlockPos) -> Option<Spot> {
    let mut best: Option<(i32, Spot)> = None;
    for dx in -8..=8 {
        for dz in -8..=8 {
            let d2 = dx * dx + dz * dz;
            if !(16..=64).contains(&d2) {
                continue;
            }
            for dy in -1..=1 {
                let feet = BlockPos::new(spawner.x + dx, spawner.y + dy, spawner.z + dz);
                if !good_stand(v, feet) {
                    continue;
                }
                let open = if dx.abs() >= dz.abs() { (-dx.signum(), 0) } else { (0, -dz.signum()) };
                let score = (d2 - 36).abs() * 4 + dy.abs();
                if best.is_none_or(|b| score < b.0) {
                    best = Some((score, Spot { feet, open }));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// The blocks that leave the stand open on one side only: the ring around the feet at two
/// heights, minus the open side's cell, and a roof over the 3x3. Bottom first, so every block
/// has something to be placed against; only cells that are open now are listed.
pub fn cover_cells(v: &dyn View, spot: Spot) -> Vec<BlockPos> {
    let f = spot.feet;
    let mut out = Vec::new();
    for dy in [0, 1, 2] {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let centre = dx == 0 && dz == 0;
                if (centre && dy < 2) || (dy < 2 && (dx, dz) == spot.open) {
                    continue;
                }
                let p = BlockPos::new(f.x + dx, f.y + dy, f.z + dz);
                if open(v, p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlazeView {
    pub distance: f64,
    pub sees_me: bool,
    /// In a volley: charging or its fireballs are in the air.
    pub volley: bool,
}

#[derive(Debug, Clone)]
pub struct Camp {
    pub health: f32,
    pub rods: u32,
    pub in_fire: bool,
    pub shield: bool,
    pub has_food: bool,
    pub arrows: i32,
    pub swing_ready: bool,
    /// A blaze sees me and the gap since the last volley is over: the next one is about to start.
    pub volley_soon: bool,
    /// Nothing hit, nothing died and no volley for a while: the blazes keep their distance.
    pub idle: bool,
    pub blazes: Vec<BlazeView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Enough rods and nobody near.
    Done,
    /// Seal the open side and rest in cover until healthy.
    Recover,
    StepOutOfFire,
    /// Raise the shield toward blaze `i`.
    Shield(usize),
    Strike(usize),
    /// Walk out of cover toward blaze `i` to get it in sword range.
    Advance(usize),
    Shoot(usize),
    Eat,
    Wait,
}

fn nearest(c: &Camp, pick: impl Fn(&BlazeView) -> bool) -> Option<usize> {
    c.blazes.iter().enumerate().filter(|b| pick(b.1)).min_by(|a, b| a.1.distance.total_cmp(&b.1.distance)).map(|b| b.0)
}

pub fn decide(c: &Camp) -> Act {
    if c.health < RETREAT_HEALTH {
        return Act::Recover;
    }
    if c.in_fire {
        return Act::StepOutOfFire;
    }
    if c.shield {
        if let Some(i) = nearest(c, |b| b.volley) {
            return Act::Shield(i);
        }
    }
    if let Some(i) = nearest(c, |b| b.distance <= MELEE_RANGE && b.sees_me).filter(|_| c.swing_ready) {
        return Act::Strike(i);
    }
    // between sword swings the shield stays up against anything close
    if c.shield {
        if let Some(i) = nearest(c, |b| b.sees_me && b.distance <= CLOSE) {
            return Act::Shield(i);
        }
    }
    // no bow while one is near: swapping to it resets the sword's swing; so walk up instead
    let crowded = c.blazes.iter().any(|b| b.sees_me && b.distance < CLOSE + 2.0);
    if (c.idle || crowded) && c.health >= RESUME_HEALTH {
        if let Some(i) = nearest(c, |b| b.sees_me && b.distance > MELEE_RANGE && b.distance <= ADVANCE_RANGE) {
            return Act::Advance(i);
        }
    }
    if c.shield && c.volley_soon {
        if let Some(i) = nearest(c, |b| b.sees_me) {
            return Act::Shield(i);
        }
    }
    if c.arrows > 0 && !crowded {
        if let Some(i) = nearest(c, |b| b.sees_me && b.distance > MELEE_RANGE) {
            return Act::Shoot(i);
        }
    }
    if c.rods >= RODS_WANTED && c.blazes.is_empty() {
        return Act::Done;
    }
    if c.health <= EAT_HEALTH && c.has_food && !c.blazes.iter().any(|b| b.sees_me) {
        return Act::Eat;
    }
    Act::Wait
}

#[derive(Debug, Clone, Copy)]
pub struct Me {
    pub armor_points: u32,
    pub health: f32,
    pub has_sword: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wither {
    /// Out of its sight; the wither effect is not worth a kill.
    Avoid,
    Fight,
    Leave,
}

/// Wither skeletons (hit = wither effect): fight only when strong, close, few, and never on a
/// bridge with gaps (knockback or a bad step ends in lava).
pub fn wither_skeletons(me: &Me, count: usize, on_gapped_bridge: bool) -> Wither {
    if me.health < RETREAT_HEALTH + 4.0 {
        return Wither::Leave;
    }
    let strong = me.armor_points >= 15 && me.health >= 18.0 && me.has_sword;
    if on_gapped_bridge || !strong || count > 2 { Wither::Avoid } else { Wither::Fight }
}

/// Whether a drop of the 50% chance was a rod: the real roll is the server's; this is for
/// counting kills against the goal.
pub fn rods_left(have: u32) -> u32 {
    RODS_WANTED.saturating_sub(have)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::nether::world::synth::Synth;

    fn camp() -> Camp {
        Camp { health: 20.0, rods: 0, in_fire: false, shield: true, has_food: true, arrows: 8, swing_ready: true, volley_soon: false, idle: false, blazes: vec![] }
    }
    fn blaze(distance: f64, sees_me: bool, volley: bool) -> BlazeView {
        BlazeView { distance, sees_me, volley }
    }

    #[test]
    fn shield_first_then_sword_then_bow() {
        let mut c = camp();
        c.blazes = vec![blaze(2.0, true, false), blaze(6.0, true, true)];
        assert_eq!(decide(&c), Act::Shield(1));
        c.blazes[1].volley = false;
        assert_eq!(decide(&c), Act::Strike(0));
        c.swing_ready = false;
        assert_eq!(decide(&c), Act::Shield(0), "between swings the shield stays up against the close one");
        c.shield = false;
        assert_eq!(decide(&c), Act::Advance(1), "no bow with one close (swapping resets the sword): walk up");
        c.blazes = vec![blaze(12.0, true, false)];
        assert_eq!(decide(&c), Act::Shoot(0));
        c.arrows = 0;
        assert_eq!(decide(&c), Act::Wait);
    }

    #[test]
    fn health_and_fire_come_first() {
        let mut c = camp();
        c.blazes = vec![blaze(5.0, true, true)];
        c.health = 9.5;
        assert_eq!(decide(&c), Act::Recover);
        c.health = 15.0;
        c.in_fire = true;
        assert_eq!(decide(&c), Act::StepOutOfFire);
    }

    #[test]
    fn the_shield_goes_up_before_the_next_volley_but_a_ready_sword_comes_first() {
        let mut c = camp();
        c.blazes = vec![blaze(8.0, true, false)];
        c.volley_soon = true;
        assert_eq!(decide(&c), Act::Shield(0));
        c.volley_soon = false;
        assert_eq!(decide(&c), Act::Shoot(0));
        c.volley_soon = true;
        c.blazes = vec![blaze(2.0, true, false)];
        assert_eq!(decide(&c), Act::Strike(0));
        c.swing_ready = false;
        assert_eq!(decide(&c), Act::Shield(0));
        c.blazes = vec![blaze(8.0, false, false)];
        assert_ne!(decide(&c), Act::Shield(0), "nothing sees me: no shield");
    }

    #[test]
    fn it_eats_between_waves_and_stops_with_seven_rods() {
        let mut c = camp();
        c.health = 12.0;
        assert_eq!(decide(&c), Act::Eat);
        c.blazes = vec![blaze(9.0, true, false)];
        c.arrows = 0;
        assert_eq!(decide(&c), Act::Wait);
        c.blazes.clear();
        c.health = 20.0;
        c.rods = RODS_WANTED;
        assert_eq!(decide(&c), Act::Done);
        assert_eq!(rods_left(3), 4);
        assert_eq!(rods_left(9), 0);
    }

    fn room() -> Synth {
        let mut w = Synth::flat("nether_bricks");
        w.set(BlockPos::new(0, 64, 0), "spawner");
        w
    }

    #[test]
    fn the_stand_is_six_blocks_from_the_spawner_open_toward_it() {
        let w = room();
        let s = choose_spot(&w, BlockPos::new(0, 64, 0)).expect("a spot");
        let d = (s.feet.x * s.feet.x + s.feet.z * s.feet.z) as f64;
        assert!((d.sqrt() - 6.0).abs() < 1.0, "{s:?}");
        assert_eq!(s.open.0.abs() + s.open.1.abs(), 1);
        // the open side faces the spawner
        assert!(s.feet.x * s.open.0 + s.feet.z * s.open.1 < 0);
    }

    #[test]
    fn no_stand_by_lava_or_on_soul_sand_next_to_it() {
        let mut w = room();
        assert!(good_stand(&w, BlockPos::new(5, 64, 0)));
        w.set(BlockPos::new(7, 64, 0), "lava");
        assert!(!good_stand(&w, BlockPos::new(5, 64, 0)));
        let mut w = room();
        w.set(BlockPos::new(5, 63, 0), "soul_sand");
        assert!(good_stand(&w, BlockPos::new(5, 64, 0)));
        w.set(BlockPos::new(8, 63, 0), "lava");
        assert!(!good_stand(&w, BlockPos::new(5, 64, 0)));
        let mut w = room();
        w.set(BlockPos::new(5, 64, 1), "fire");
        assert!(!good_stand(&w, BlockPos::new(5, 64, 0)));
    }

    #[test]
    fn the_cover_leaves_exactly_one_side_open() {
        let w = room();
        let spot = Spot { feet: BlockPos::new(6, 64, 0), open: (-1, 0) };
        let cells = cover_cells(&w, spot);
        // 7 ring cells at two heights plus the roof over all nine
        assert_eq!(cells.len(), 14 + 9);
        assert!(!cells.contains(&BlockPos::new(5, 64, 0)) && !cells.contains(&BlockPos::new(5, 65, 0)));
        assert!(cells.contains(&BlockPos::new(7, 64, 0)) && cells.contains(&BlockPos::new(6, 66, 0)));
        assert!(!cells.contains(&BlockPos::new(6, 64, 0)));
        let ys: Vec<i32> = cells.iter().map(|c| c.y).collect();
        assert!(ys.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn wither_skeletons_are_avoided_unless_strong() {
        let strong = Me { armor_points: 18, health: 20.0, has_sword: true };
        assert_eq!(wither_skeletons(&strong, 1, false), Wither::Fight);
        assert_eq!(wither_skeletons(&strong, 3, false), Wither::Avoid);
        assert_eq!(wither_skeletons(&strong, 1, true), Wither::Avoid);
        assert_eq!(wither_skeletons(&Me { armor_points: 8, ..strong }, 1, false), Wither::Avoid);
        assert_eq!(wither_skeletons(&Me { health: 12.0, ..strong }, 1, false), Wither::Leave);
    }

    #[test]
    fn idle_and_healthy_it_walks_up_to_a_blaze_that_keeps_its_distance() {
        let mut c = camp();
        c.blazes = vec![BlazeView { distance: 7.0, sees_me: true, volley: false }];
        c.idle = true;
        assert_eq!(decide(&c), Act::Advance(0));
        c.health = 12.0;
        assert_ne!(decide(&c), Act::Advance(0), "hurt: stay in cover");
        c.health = 20.0;
        c.blazes[0].distance = 30.0;
        assert_ne!(decide(&c), Act::Advance(0), "too far to walk to");
    }
}
