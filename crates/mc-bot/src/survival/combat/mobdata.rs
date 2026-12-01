//! Per-mob data for protocol 767 (1.21.1) entity type ids: how dangerous it is, how far it hits,
//! and the tactic combat should prefer. Pure data; decisions consult [`profile`].

use super::mobs::PLAYER_TYPE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tactic {
    /// Close in and use the sword.
    Melee,
    /// Shoot from range, kite when it closes in.
    Bow,
    /// Do not engage; stay out of its way.
    Avoid,
    /// Run, never fight.
    Flee,
}

#[derive(Debug, Clone, Copy)]
pub struct Profile {
    pub name: &'static str,
    /// 0 harmless .. 10 lethal.
    pub danger: u8,
    /// Melee reach in blocks (0 if it never melees).
    pub reach: f64,
    /// Range of its ranged attack (0 if none).
    pub range: f64,
    pub fire: bool,
    pub explodes: bool,
    /// Only hostile once provoked.
    pub neutral: bool,
    pub tactic: Tactic,
}

const fn p(name: &'static str, danger: u8, reach: f64, range: f64, tactic: Tactic) -> Profile {
    Profile { name, danger, reach, range, fire: false, explodes: false, neutral: false, tactic }
}
const fn neutral(mut x: Profile) -> Profile {
    x.neutral = true;
    x
}
const fn fire(mut x: Profile) -> Profile {
    x.fire = true;
    x
}

use Tactic::*;

/// Entity type id -> profile. `None` for players and every non-hostile entity.
pub fn profile(type_id: i32) -> Option<Profile> {
    if type_id == PLAYER_TYPE {
        return None;
    }
    Some(match type_id {
        8 => fire(p("blaze", 6, 0.0, 48.0, Bow)),
        11 => p("bogged", 4, 0.0, 15.0, Bow),
        12 => p("breeze", 6, 0.0, 20.0, Avoid),
        16 => p("cave_spider", 4, 1.0, 0.0, Melee),
        23 => Profile { explodes: true, ..p("creeper", 8, 0.0, 0.0, Bow) },
        27 => p("drowned", 4, 1.0, 16.0, Melee),
        29 => p("elder_guardian", 8, 0.0, 16.0, Avoid),
        33 => neutral(p("enderman", 7, 1.2, 0.0, Melee)),
        34 => p("endermite", 2, 1.0, 0.0, Melee),
        35 => p("evoker", 8, 0.0, 16.0, Bow),
        45 => fire(p("ghast", 7, 0.0, 64.0, Bow)),
        50 => p("guardian", 5, 0.0, 15.0, Avoid),
        51 => p("hoglin", 6, 1.5, 0.0, Melee),
        54 => p("husk", 4, 1.0, 0.0, Melee),
        67 => p("magma_cube", 4, 1.0, 0.0, Melee),
        76 => p("phantom", 5, 1.0, 0.0, Melee),
        78 => neutral(p("piglin", 5, 1.0, 15.0, Melee)),
        79 => p("piglin_brute", 8, 1.0, 0.0, Flee),
        80 => p("pillager", 6, 0.0, 15.0, Bow),
        85 => p("ravager", 9, 2.0, 0.0, Flee),
        90 => p("silverfish", 2, 1.0, 0.0, Melee),
        91 => p("skeleton", 5, 0.0, 15.0, Bow),
        93 => p("slime", 3, 1.0, 0.0, Melee),
        100 => p("spider", 4, 1.0, 0.0, Melee),
        102 => p("stray", 5, 0.0, 15.0, Bow),
        112 => p("vex", 6, 1.0, 0.0, Melee),
        114 => p("vindicator", 7, 1.5, 0.0, Melee),
        116 => p("warden", 10, 3.0, 20.0, Flee),
        // Witch.java:66 RangedAttackGoal range 10 (the potion choice uses 8 for slowness)
        118 => p("witch", 6, 0.0, 10.0, Bow),
        120 => fire(p("wither_skeleton", 7, 1.2, 0.0, Melee)),
        123 => p("zoglin", 6, 1.5, 0.0, Melee),
        124 => p("zombie", 4, 1.0, 0.0, Melee),
        126 => p("zombie_villager", 4, 1.0, 0.0, Melee),
        127 => neutral(p("zombified_piglin", 5, 1.0, 0.0, Melee)),
        _ => return None,
    })
}

/// ((width, height), max health, speed in blocks per second) for the collision box and fight.
pub fn body(type_id: i32) -> ((f64, f64), f32, f64) {
    match type_id {
        8 => ((0.6, 1.8), 20.0, 1.2),
        11 | 102 | 91 => ((0.6, 1.99), 20.0, 2.75),
        12 => ((0.6, 1.77), 30.0, 3.0),
        16 => ((0.7, 0.5), 12.0, 4.0),
        27 | 54 | 126 | 124 => ((0.6, 1.95), 20.0, 2.3),
        29 => ((1.99, 1.99), 80.0, 2.0),
        33 => ((0.6, 2.9), 40.0, 4.3),
        34 => ((0.4, 0.3), 8.0, 3.0),
        35 | 80 | 114 | 118 => ((0.6, 1.95), if type_id == 114 { 24.0 } else { 26.0 }, 2.5),
        45 => ((4.0, 4.0), 10.0, 1.0),
        50 => ((0.85, 0.85), 30.0, 3.0),
        51 | 123 => ((1.4, 1.4), 40.0, 5.0),
        67 | 93 => ((0.52, 0.52), 1.0, 2.0),
        76 => ((0.9, 0.5), 20.0, 3.0),
        78 | 79 | 127 => ((0.6, 1.95), if type_id == 79 { 50.0 } else { 16.0 }, 2.8),
        85 => ((1.95, 2.2), 100.0, 2.5),
        90 => ((0.4, 0.3), 8.0, 4.0),
        112 => ((0.4, 0.8), 14.0, 5.0),
        116 => ((0.9, 2.9), 500.0, 4.0),
        120 => ((0.7, 2.4), 20.0, 2.5),
        _ => ((0.6, 1.95), 20.0, 2.5),
    }
}

/// Looking an enderman in the head angers it.
pub fn gaze_angers(type_id: i32) -> bool {
    type_id == 33
}

/// Slime and magma cube: size 1 small, 2 medium, 4 big. Hit points and damage scale with size.
pub fn slime_health(size: i32) -> f32 {
    if size <= 1 { 1.0 } else { (size * size) as f32 }
}

/// Whether an arrow may be loosed at this mob: known, not a never-fight mob, and not neutral
/// unless it has turned on the bot.
pub fn may_shoot(type_id: i32, provoked: bool) -> bool {
    profile(type_id).is_some_and(|m| m.tactic != Flee && (!m.neutral || provoked))
}

/// Whether the fight should be taken at all with this much gear (`strong`) at this health.
pub fn engage(type_id: i32, provoked: bool, strong: bool) -> Tactic {
    let Some(m) = profile(type_id) else { return Avoid };
    if m.neutral && !provoked {
        return Avoid;
    }
    match m.tactic {
        Flee if m.danger < 10 && strong && type_id != 116 => Melee,
        t => t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_and_animals_are_not_in_the_table() {
        assert!(profile(128).is_none());
        assert!(profile(21).is_none()); // chicken
        assert!(profile(113).is_none()); // villager
    }

    #[test]
    fn warden_is_always_fled_even_when_strong() {
        assert_eq!(engage(116, true, true), Tactic::Flee);
        assert_eq!(engage(85, true, false), Tactic::Flee);
        assert_eq!(engage(85, true, true), Tactic::Melee);
    }

    #[test]
    fn neutral_mobs_are_left_alone_until_provoked() {
        assert_eq!(engage(127, false, true), Tactic::Avoid);
        assert_eq!(engage(33, false, true), Tactic::Avoid);
        assert_eq!(engage(33, true, true), Tactic::Melee);
        assert!(gaze_angers(33) && !gaze_angers(124));
    }

    #[test]
    fn ranged_mobs_are_shot_and_creepers_too() {
        for id in [91, 102, 80, 118, 23, 45] {
            assert_eq!(engage(id, false, true), Tactic::Bow, "{id}");
        }
        assert!(profile(23).unwrap().explodes && profile(8).unwrap().fire);
    }

    #[test]
    fn slime_sizes_scale() {
        assert!(slime_health(1) < slime_health(2) && slime_health(2) < slime_health(4));
    }

    #[test]
    fn profile_names_match_registry() {
        for id in 0..130 {
            if let Some(pr) = profile(id) {
                assert_eq!(crate::data::entities::snapshot_name(id), Some(pr.name), "type id {id}");
            }
        }
    }
}
