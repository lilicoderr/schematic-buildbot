//! Nether decisions that keep the bot alive: piglins, ghasts, fortresses and bastions, and the
//! way back to the portal it came through. Pure; the executors ask these before acting.

use super::dimension::Dim;
use super::memory::{Place, PortalMemory};

/// Piglins stay calm toward a player wearing at least one piece of golden armor.
pub fn piglins_calm(worn: &[&str]) -> bool {
    worn.iter().any(|w| w.starts_with("golden_") && ["helmet", "chestplate", "leggings", "boots"].iter().any(|s| w.ends_with(s)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ghast {
    Ignore,
    /// Get out of its line of sight (put a block between).
    Cover,
    /// Too hurt to wait it out: back to the portal.
    Retreat,
}

/// A ghast shoots from up to about 100 blocks when it sees the player.
pub fn ghast(distance: f64, line_of_sight: bool, health: f32) -> Ghast {
    if !line_of_sight || distance > 96.0 {
        return Ghast::Ignore;
    }
    if health <= 8.0 { Ghast::Retreat } else { Ghast::Cover }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Structure {
    Fortress,
    Bastion,
}

/// What the blocks near the bot say about the structure it is entering (counts in a small box).
pub fn structure(nether_bricks: u32, blackstone_bricks: u32, gilded: u32) -> Option<Structure> {
    if gilded > 0 || blackstone_bricks >= 12 {
        Some(Structure::Bastion)
    } else if nether_bricks >= 12 {
        Some(Structure::Fortress)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Strength {
    pub armor_points: u32,
    pub health: f32,
    pub has_sword: bool,
    pub golden_armor: bool,
}

/// Whether to go in. Fortresses have blazes and wither skeletons, bastions have brutes that
/// ignore gold: both need real armor. A bastion also wants the gold armor for the piglins.
pub fn enter_structure(s: Structure, me: &Strength) -> bool {
    let strong = me.armor_points >= 15 && me.health >= 18.0 && me.has_sword;
    match s {
        Structure::Fortress => strong,
        Structure::Bastion => strong && me.golden_armor,
    }
}

/// Where to walk to get home: the nearest portal of this dimension that is known to lead
/// somewhere (the way back is an expectation, see `PortalMemory::crossed`).
pub fn way_back(mem: &PortalMemory, here: Place) -> Option<Place> {
    let home = if here.dim == Dim::Nether { Dim::Overworld } else { Dim::Nether };
    mem.portals.iter()
        .filter(|p| p.place.dim == here.dim && p.leads_to.is_some_and(|t| t.dim == home))
        .min_by_key(|p| {
            let (x, z) = (i64::from(p.place.at.x - here.at.x), i64::from(p.place.at.z - here.at.z));
            x * x + z * z
        })
        .map(|p| p.place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::BlockPos;

    fn place(dim: Dim, x: i32, z: i32) -> Place {
        Place { dim, at: BlockPos::new(x, 64, z) }
    }

    #[test]
    fn one_golden_piece_calms_piglins() {
        assert!(piglins_calm(&["iron_chestplate", "golden_boots"]));
        assert!(!piglins_calm(&["iron_helmet", "golden_apple"]));
        assert!(!piglins_calm(&[]));
    }

    #[test]
    fn ghasts_in_sight_make_the_bot_take_cover_or_leave() {
        assert_eq!(ghast(50.0, false, 20.0), Ghast::Ignore);
        assert_eq!(ghast(120.0, true, 20.0), Ghast::Ignore);
        assert_eq!(ghast(50.0, true, 20.0), Ghast::Cover);
        assert_eq!(ghast(50.0, true, 6.0), Ghast::Retreat);
    }

    #[test]
    fn structures_are_entered_only_when_strong() {
        assert_eq!(structure(30, 0, 0), Some(Structure::Fortress));
        assert_eq!(structure(30, 0, 1), Some(Structure::Bastion));
        assert_eq!(structure(3, 2, 0), None);
        let weak = Strength { armor_points: 7, health: 20.0, has_sword: true, golden_armor: true };
        let strong = Strength { armor_points: 18, ..weak };
        assert!(!enter_structure(Structure::Fortress, &weak));
        assert!(enter_structure(Structure::Fortress, &strong));
        assert!(!enter_structure(Structure::Bastion, &Strength { golden_armor: false, ..strong }));
        assert!(enter_structure(Structure::Bastion, &strong));
        assert!(!enter_structure(Structure::Fortress, &Strength { health: 10.0, ..strong }));
    }

    #[test]
    fn the_way_back_is_the_nearest_portal_that_leads_home() {
        let mut mem = PortalMemory::default();
        mem.remember(place(Dim::Nether, 10, 10), None);
        mem.crossed(place(Dim::Overworld, 100, 100), place(Dim::Nether, 12, 12));
        mem.crossed(place(Dim::Overworld, 800, 0), place(Dim::Nether, 100, 0));
        let here = place(Dim::Nether, 20, 20);
        // the unlinked portal at 10,10 is nearer but leads nowhere known
        assert_eq!(way_back(&mem, here), Some(place(Dim::Nether, 12, 12)));
        assert_eq!(way_back(&PortalMemory::default(), here), None);
    }
}
