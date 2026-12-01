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
/// Eye to hitbox distance within which a swing is sent (a little under the 3.0 the server allows).
pub const STRIKE_REACH: f64 = 2.9;
/// The highest a blaze may hang over my feet for a walk-up to put it in reach.
const LOW_BLAZE: f64 = 2.5;
/// Blazes within this many blocks count toward the wave size.
const COUNT_RADIUS: f64 = 10.0;
/// More than this many near blazes: no walking out of the cover.
pub const CROWD_COUNT: usize = 4;
/// More than this many near blazes: seal the cover for a while.
pub const FLEE_COUNT: usize = 6;
/// Health needed to leave the cover for a blaze while fireballs fly.
const STEP_UP_HEALTH: f32 = 18.0;
/// A low blaze this close (feet to feet) is walked up to for the sword.
const NEAR_ADVANCE: f64 = 6.5;
/// Blazes that keep out of reach and out of fire are walked up to when closer than this.
pub const ADVANCE_RANGE: f64 = 12.0;
/// Seconds without a hit, a kill or a volley before the bot goes out to them.
pub const IDLE_SECS: f64 = 12.0;
/// Blazes farther than `COUNT_RADIUS` are shot at from the cover only down to this many arrows:
/// the last ones are kept for the blazes that hang close.
pub const ARROW_RESERVE: i32 = 8;
/// The bow reaches the far blazes of a pile-up out to this distance.
pub const FAR_RANGE: f64 = 24.0;
/// Hunger bar below which the bot eats (natural regeneration needs 18 or more).
pub const REGEN_HUNGER: i32 = 18;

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

/// The stand next to a spawner: 1 to 3 blocks away (blazes appear within 4 of it, so they
/// start inside the sword's reach), as close to 2 as possible, open toward it. A fortress that
/// leaves no such cell gets the old far stand (4 to 8 blocks).
pub fn choose_spot(v: &dyn View, spawner: BlockPos) -> Option<Spot> {
    spot_between(v, spawner, 1, 9, 4).or_else(|| spot_between(v, spawner, 16, 64, 36))
}

/// The best stand with squared distance (sideways) in `lo..=hi`, nearest to `want`.
fn spot_between(v: &dyn View, spawner: BlockPos, lo: i32, hi: i32, want: i32) -> Option<Spot> {
    let mut best: Option<(i32, Spot)> = None;
    for dx in -8..=8 {
        for dz in -8..=8 {
            let d2 = dx * dx + dz * dz;
            if !(lo..=hi).contains(&d2) {
                continue;
            }
            for dy in -1..=1 {
                let feet = BlockPos::new(spawner.x + dx, spawner.y + dy, spawner.z + dz);
                if !good_stand(v, feet) {
                    continue;
                }
                let open = if dx.abs() >= dz.abs() { (-dx.signum(), 0) } else { (0, -dz.signum()) };
                let score = (d2 - want).abs() * 4 + dy.abs();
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
    /// Feet to feet.
    pub distance: f64,
    pub sees_me: bool,
    /// In a volley: charging or its fireballs are in the air.
    pub volley: bool,
    /// Eye to the nearest point of its hitbox: what the sword's reach is measured against.
    pub eye_dist: f64,
    /// Its feet minus mine: blazes hover above the sword's reach.
    pub dy: f64,
    /// Hit points left: a wounded blaze is finished before a fresh one is started.
    pub health: f32,
    /// An arrow from the stand reaches it: in sight and nothing of the cover in the arc.
    pub line: bool,
}

impl BlazeView {
    /// A sword swing would land.
    pub fn in_reach(&self) -> bool {
        self.eye_dist <= STRIKE_REACH
    }
}

#[derive(Debug, Clone)]
pub struct Camp {
    pub health: f32,
    pub rods: u32,
    pub in_fire: bool,
    pub shield: bool,
    pub has_food: bool,
    /// The hunger bar (20 is full).
    pub hunger: i32,
    pub arrows: i32,
    pub swing_ready: bool,
    /// A fireball is predicted to arrive within a few ticks (tracked small fireballs).
    pub incoming: bool,
    /// The shield was raised a moment ago: keep it up for the committed ticks.
    pub hold_shield: bool,
    /// A walk out of cover ended a moment ago: no new one yet.
    pub cooling: bool,
    /// A retreat ended a moment ago: no new one yet.
    pub hide_cooling: bool,
    /// Nothing hit me and nothing died for a while: the blazes keep their distance.
    pub idle: bool,
    pub blazes: Vec<BlazeView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Enough rods and nobody near.
    Done,
    /// Seal the open side and rest in cover until healthy.
    Recover,
    /// Seal the open side for a while: too many blazes at once.
    Hide,
    StepOutOfFire,
    /// Raise the shield toward blaze `i`.
    Shield(usize),
    Strike(usize),
    /// Walk out of cover toward blaze `i` to get it in sword range (only without a bow).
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
    // a wave: past the cap the sword cannot keep up; past the lower one it stays in the cover
    let near = c.blazes.iter().filter(|b| b.distance <= COUNT_RADIUS).count();
    let reachable = nearest(c, |b| b.in_reach() && b.sees_me);
    if let Some(i) = reachable.filter(|_| c.swing_ready) {
        return Act::Strike(i);
    }
    if near > FLEE_COUNT && !c.hide_cooling {
        return Act::Hide;
    }
    // a blaze that hangs low and close is cheaper to cut down than to shoot (a swing is a
    // sure 6, a draw takes a second and a lull between volleys): step up to it (with health to spare, even through a barrage: the walk is
    // committed and the shield comes back at the next swing)
    if reachable.is_none() && !c.cooling && near <= CROWD_COUNT && c.health >= STEP_UP_HEALTH {
        if let Some(i) = nearest(c, |b| b.sees_me && !b.in_reach() && b.distance <= NEAR_ADVANCE && b.dy <= LOW_BLAZE) {
            return Act::Advance(i);
        }
    }
    // the shield answers a fireball that is on its way (not the metadata bit, which says only
    // that a blaze charges), and stays up for its committed ticks instead of flickering
    if c.shield && (c.incoming || c.hold_shield) {
        if let Some(i) = nearest(c, |b| b.sees_me).or_else(|| nearest(c, |_| true)) {
            return Act::Shield(i);
        }
    }
    // between sword swings the shield stays up against anything in reach
    if c.shield {
        if let Some(i) = reachable {
            return Act::Shield(i);
        }
    }
    // the bow is the weapon for a blaze beyond reach or hovering above it; never swap to it
    // with one in reach (that resets the sword's swing)
    // a far blaze (past the count radius) is shot only while the arrows are above the reserve
    if c.arrows > 0 && reachable.is_none() {
        let shootable = |b: &BlazeView| b.line && !b.in_reach() && (b.distance <= COUNT_RADIUS || c.arrows > ARROW_RESERVE);
        let weakest = c.blazes.iter().enumerate().filter(|b| shootable(b.1)).min_by(|a, b| a.1.health.total_cmp(&b.1.health).then(a.1.distance.total_cmp(&b.1.distance))).map(|b| b.0);
        if let Some(i) = weakest {
            return Act::Shoot(i);
        }
    }
    // hungry and healing is wanted, no fireball on its way: a meal now (natural regeneration
    // stops below 18 hunger, so waiting out the wave at 17 health never heals)
    if c.has_food && c.hunger < REGEN_HUNGER && c.health < 20.0 && !c.incoming {
        return Act::Eat;
    }
    // nobody sees me (they hover behind the cover) or there are no arrows: after a quiet while
    // walk out toward the nearest, a blaze without a bow only if it hangs low enough to reach
    if c.idle && !c.cooling && near <= CROWD_COUNT && c.health >= RESUME_HEALTH && (c.arrows == 0 || !c.blazes.iter().any(|b| b.line)) {
        if let Some(i) = nearest(c, |b| !b.in_reach() && b.distance <= ADVANCE_RANGE && (c.arrows > 0 || (b.sees_me && b.dy <= LOW_BLAZE))) {
            return Act::Advance(i);
        }
    }
    // a pile-up hanging 11 to 24 blocks out with no line from the cover: step out for one (the
    // bow only, above the arrow reserve), never with a crowd close or with the health low
    if !c.cooling && near <= CROWD_COUNT && c.health >= RESUME_HEALTH && c.arrows > ARROW_RESERVE && reachable.is_none() {
        if let Some(i) = nearest(c, |b| !b.line && !b.in_reach() && b.distance <= FAR_RANGE && b.distance > COUNT_RADIUS) {
            return Act::Advance(i);
        }
    }
    if c.rods >= RODS_WANTED && c.blazes.is_empty() {
        return Act::Done;
    }
    // a quiet while below the walk-up health: a meal gets it back instead of waiting forever
    let stalled = c.idle && c.health < RESUME_HEALTH;
    if c.has_food && ((c.health <= EAT_HEALTH && !c.blazes.iter().any(|b| b.sees_me)) || stalled) {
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
        Camp { health: 20.0, rods: 0, in_fire: false, shield: true, has_food: true, hunger: 20, arrows: 8, swing_ready: true, incoming: false, hold_shield: false, cooling: false, hide_cooling: false, idle: false, blazes: vec![] }
    }
    /// A blaze `distance` away at my level (eye distance a little under it).
    fn blaze(distance: f64, sees_me: bool, volley: bool) -> BlazeView {
        BlazeView { distance, sees_me, volley, eye_dist: (distance - 0.5).max(0.0), dy: 0.0, health: 20.0, line: sees_me }
    }
    /// A blaze hovering `dy` above my feet, `flat` blocks away horizontally.
    fn hover(flat: f64, dy: f64) -> BlazeView {
        let eye_dist = ((flat - 0.3).max(0.0)).hypot((dy - 1.62).max(0.0));
        BlazeView { distance: flat.hypot(dy), sees_me: true, volley: false, eye_dist, dy, health: 20.0, line: true }
    }

    #[test]
    fn sword_in_reach_bow_beyond_and_shield_only_for_a_fireball_on_its_way() {
        let mut c = camp();
        c.blazes = vec![blaze(2.0, true, false), blaze(6.0, true, true)];
        assert_eq!(decide(&c), Act::Strike(0));
        c.swing_ready = false;
        assert_eq!(decide(&c), Act::Shield(0), "between swings the shield stays up against the one in reach");
        c.shield = false;
        assert_eq!(decide(&c), Act::Wait, "no bow swap with one in reach");
        c.blazes = vec![blaze(12.0, true, false)];
        c.arrows = ARROW_RESERVE + 1;
        assert_eq!(decide(&c), Act::Shoot(0));
        c.arrows = 0;
        assert_eq!(decide(&c), Act::Wait);
        let mut c = camp();
        c.blazes = vec![BlazeView { volley: true, ..hover(6.0, 4.0) }];
        assert_eq!(decide(&c), Act::Shoot(0), "a charging blaze alone does not raise the shield");
        c.incoming = true;
        assert_eq!(decide(&c), Act::Shield(0));
    }

    #[test]
    fn a_hovering_blaze_above_reach_is_shot_not_walked_to() {
        let mut c = camp();
        c.idle = true;
        c.blazes = vec![hover(2.0, 4.5)];
        assert!(!c.blazes[0].in_reach(), "2 blocks out and 4.5 up is beyond the 3.0 reach");
        assert_eq!(decide(&c), Act::Shoot(0));
        c.blazes = vec![hover(1.0, 2.5)];
        assert!(c.blazes[0].in_reach());
        assert_eq!(decide(&c), Act::Strike(0));
    }

    #[test]
    fn the_shield_commits_and_does_not_flicker_with_advance() {
        let mut c = camp();
        c.blazes = vec![blaze(8.0, true, false)];
        c.hold_shield = true;
        assert_eq!(decide(&c), Act::Shield(0), "committed ticks keep it up with nothing in the air");
        c.hold_shield = false;
        c.idle = true;
        c.arrows = 0;
        c.cooling = true;
        assert_eq!(decide(&c), Act::Wait, "no new walk-up right after one");
        c.cooling = false;
        assert_eq!(decide(&c), Act::Advance(0), "bowless and idle: walk up to a low blaze");
        c.blazes = vec![hover(5.0, 6.0)];
        assert_ne!(decide(&c), Act::Advance(0), "too high to ever reach");
    }

    #[test]
    fn blazes_that_hide_behind_the_cover_are_walked_out_to_after_a_quiet_while() {
        let mut c = camp();
        c.blazes = vec![blaze(7.0, false, false)];
        assert_eq!(decide(&c), Act::Wait, "not idle yet");
        c.idle = true;
        assert_eq!(decide(&c), Act::Advance(0), "nobody sees me: step out to get a line for the bow");
        c.blazes.push(blaze(9.0, true, false));
        assert_eq!(decide(&c), Act::Shoot(1), "one in sight: shoot it from the cover");
    }

    #[test]
    fn a_blaze_in_sight_behind_a_cover_wall_is_not_shot_at() {
        let mut c = camp();
        c.blazes = vec![BlazeView { line: false, ..blaze(7.0, true, false) }];
        assert_eq!(decide(&c), Act::Wait, "the arrow would hit the wall");
        c.idle = true;
        assert_eq!(decide(&c), Act::Advance(0));
    }

    #[test]
    fn a_low_close_blaze_is_cut_down_a_high_one_is_shot() {
        let mut c = camp();
        c.blazes = vec![blaze(5.0, true, false)];
        assert_eq!(decide(&c), Act::Advance(0));
        c.cooling = true;
        assert_eq!(decide(&c), Act::Shoot(0), "right after a walk-up the bow does the work");
        c.cooling = false;
        c.blazes = vec![hover(3.0, 4.5)];
        assert_eq!(decide(&c), Act::Shoot(0), "hovering above the sword's reach");
        c.blazes = vec![blaze(5.0, true, false)];
        c.incoming = true;
        assert_eq!(decide(&c), Act::Advance(0), "healthy: the walk-up wins over the shield");
        c.health = 17.0;
        assert_eq!(decide(&c), Act::Shield(0), "less healthy: shield first");
        c.health = 14.0;
        assert_ne!(decide(&c), Act::Advance(0), "hurt: stay in cover");
    }

    #[test]
    fn a_stalled_health_just_under_the_walk_up_level_is_eaten_back() {
        let mut c = camp();
        c.arrows = 0;
        c.shield = false;
        c.health = 15.0;
        c.blazes = vec![hover(5.0, 6.0)];
        assert_eq!(decide(&c), Act::Wait);
        c.idle = true;
        assert_eq!(decide(&c), Act::Eat, "nothing happens and health does not rise: eat");
    }

    #[test]
    fn shots_finish_the_wounded_blaze_first() {
        let mut c = camp();
        c.blazes = vec![hover(6.0, 4.0), hover(9.0, 4.0)];
        assert_eq!(decide(&c), Act::Shoot(0), "equal health: the nearer");
        c.blazes[1].health = 7.0;
        assert_eq!(decide(&c), Act::Shoot(1));
    }

    #[test]
    fn more_than_four_near_blazes_keep_the_bot_in_the_cover_more_than_six_make_it_hide() {
        let mut c = camp();
        c.idle = true;
        c.health = 20.0;
        c.blazes = (0..5).map(|_| blaze(5.0, true, false)).collect();
        assert_ne!(decide(&c), Act::Advance(0), "a crowd: no walk out of the cover");
        c.blazes.push(blaze(5.0, true, false));
        c.blazes.push(blaze(5.0, true, false));
        assert_eq!(c.blazes.len(), 7);
        assert_eq!(decide(&c), Act::Hide);
        c.hide_cooling = true;
        assert_ne!(decide(&c), Act::Hide, "no hiding twice in a row");
        c.hide_cooling = false;
        c.blazes.iter_mut().for_each(|b| b.distance = 30.0);
        assert_ne!(decide(&c), Act::Hide, "far ones are not counted");
    }

    #[test]
    fn a_crowd_in_reach_is_cut_down_nearest_first() {
        let mut c = camp();
        c.blazes = vec![blaze(4.0, true, false), blaze(2.0, true, false), blaze(3.0, true, false), blaze(5.0, true, false), blaze(6.0, true, false)];
        assert_eq!(decide(&c), Act::Strike(1));
        c.incoming = true;
        assert_eq!(decide(&c), Act::Strike(1), "the sword is ready: the swing comes before the shield");
        c.swing_ready = false;
        assert_eq!(decide(&c), Act::Shield(1));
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
    fn the_stand_is_two_blocks_from_the_spawner_open_toward_it() {
        let w = room();
        let s = choose_spot(&w, BlockPos::new(0, 64, 0)).expect("a spot");
        let d = (s.feet.x * s.feet.x + s.feet.z * s.feet.z) as f64;
        assert!((d.sqrt() - 2.0).abs() < 1.0, "{s:?}");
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
    fn bowless_and_idle_it_walks_up_to_a_blaze_that_keeps_its_distance() {
        let mut c = camp();
        c.arrows = 0;
        c.blazes = vec![blaze(7.0, true, false)];
        c.idle = true;
        assert_eq!(decide(&c), Act::Advance(0));
        c.health = 12.0;
        assert_ne!(decide(&c), Act::Advance(0), "hurt: stay in cover");
        c.health = 20.0;
        c.blazes[0].distance = 30.0;
        assert_ne!(decide(&c), Act::Advance(0), "too far to walk to");
    }

    #[test]
    fn hungry_and_hurt_with_no_fireball_on_its_way_it_eats() {
        let mut c = camp();
        c.health = 17.0;
        c.hunger = 16;
        c.arrows = 0;
        c.shield = false;
        c.blazes = vec![hover(7.0, 6.0)];
        assert_eq!(decide(&c), Act::Eat, "natural regeneration needs 18 hunger: eat at 17 health");
        c.incoming = true;
        assert_ne!(decide(&c), Act::Eat, "a fireball on its way: no meal now");
        c.incoming = false;
        c.hunger = 18;
        assert_ne!(decide(&c), Act::Eat, "fed enough to regenerate");
    }

    #[test]
    fn a_far_blaze_with_a_line_is_shot_down_to_the_arrow_reserve_not_below() {
        let mut c = camp();
        c.arrows = ARROW_RESERVE + 1;
        c.blazes = vec![BlazeView { line: true, ..blaze(18.0, true, false) }];
        assert_eq!(decide(&c), Act::Shoot(0), "above the reserve: a far shot");
        c.arrows = ARROW_RESERVE;
        assert_ne!(decide(&c), Act::Shoot(0), "at the reserve: the last arrows stay for close blazes");
        c.blazes = vec![BlazeView { line: true, ..blaze(8.0, true, false) }];
        assert_eq!(decide(&c), Act::Shoot(0), "a close blaze takes the reserve too");
    }

    #[test]
    fn a_pile_up_out_of_sight_is_walked_out_to_for_a_line() {
        let mut c = camp();
        c.arrows = ARROW_RESERVE + 4;
        c.blazes = (0..6).map(|i| BlazeView { line: false, sees_me: false, ..blaze(12.0 + i as f64, false, false) }).collect();
        assert_eq!(decide(&c), Act::Advance(0), "no line from the cover, 12 blocks out: step out");
        c.cooling = true;
        assert_eq!(decide(&c), Act::Wait, "no new walk right after one");
        c.cooling = false;
        c.health = 12.0;
        assert_ne!(decide(&c), Act::Advance(0), "hurt: stay in cover");
    }
}
