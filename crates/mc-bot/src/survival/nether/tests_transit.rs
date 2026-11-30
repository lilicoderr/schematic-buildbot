//! The portal flows on a mock that plays the server's linking rule (docs/RE/nether.md).

use super::dimension::Dim;
use super::memory::{exit_search, return_plan, Place, PortalMemory, Return};
use super::portal_link::{arrival, linked};
use super::transit::{nether_crossing, obsidian_needed, return_home, Transit};
use crate::survival::act::error::{fail, Result};
use crate::world::BlockPos;

fn p(dim: Dim, x: i32, z: i32) -> Place {
    Place { dim, at: BlockPos::new(x, 64, z) }
}

struct Mock {
    place: Place,
    obsidian: i32,
    mem: PortalMemory,
    origin: Option<Place>,
    /// The portals that really exist in the worlds.
    world: Vec<Place>,
    built: u32,
    walked: u32,
}

impl Mock {
    fn new(place: Place, obsidian: i32, world: Vec<Place>) -> Self {
        Mock { place, obsidian, mem: PortalMemory::default(), origin: None, world, built: 0, walked: 0 }
    }
}

impl Transit for Mock {
    fn here(&self) -> Place {
        self.place
    }
    fn count(&self, item: &str) -> i32 {
        if item == "obsidian" { self.obsidian } else { 0 }
    }
    fn memory(&self) -> &PortalMemory {
        &self.mem
    }
    fn origin(&self) -> Option<Place> {
        self.origin
    }
    fn travel_near(&mut self, at: BlockPos, _within: i32) -> Result<()> {
        self.walked += 1;
        self.place.at = at;
        Ok(())
    }
    fn build_portal(&mut self) -> Result<BlockPos> {
        if self.obsidian < 10 {
            return fail("no obsidian");
        }
        self.obsidian -= 10;
        self.built += 1;
        self.world.push(self.place);
        Ok(self.place.at)
    }
    fn portal_nearby(&self, radius: i32) -> Option<BlockPos> {
        let h = self.place.at;
        let hit = |q: &&Place| q.dim == self.place.dim && (q.at.x - h.x).abs() <= radius && (q.at.z - h.z).abs() <= radius;
        self.world.iter().find(hit).map(|q| q.at)
    }
    fn cross(&mut self, portal: BlockPos) -> Result<Place> {
        let from = Place { dim: self.place.dim, at: portal };
        assert!(self.world.contains(&from), "no portal at {portal:?}");
        let (dim, (x, z), half) = exit_search(from.dim, from.at).unwrap();
        let d = |q: &Place| (i64::from(q.at.x - x).pow(2) + i64::from(q.at.z - z).pow(2), q.at.y);
        let hit = |q: &&Place| q.dim == dim && (q.at.x - x).abs() <= half && (q.at.z - z).abs() <= half;
        let exit = match self.world.iter().filter(hit).min_by_key(|q| d(q)) {
            Some(q) => *q,
            None => {
                let q = Place { dim, at: BlockPos::new(x, from.at.y, z) };
                self.world.push(q);
                q
            }
        };
        self.mem.crossed(from, exit);
        if dim == Dim::Nether {
            self.origin = Some(from);
        }
        self.place = exit;
        Ok(exit)
    }
}

#[test]
fn the_search_squares_are_16_in_the_nether_and_128_in_the_overworld() {
    let mut mem = PortalMemory::default();
    mem.remember(p(Dim::Nether, 116, 0), None);
    let from = |x| p(Dim::Overworld, x, 0);
    assert_eq!(linked(&mem, from(800)), Some(p(Dim::Nether, 116, 0)));
    assert_eq!(linked(&mem, from(800 + 8)), Some(p(Dim::Nether, 116, 0)));
    assert_eq!(linked(&mem, from(800 - 8)), None);
    assert_eq!(linked(&mem, from(800 - 8 * 17)), None);
    let mut mem = PortalMemory::default();
    mem.remember(p(Dim::Overworld, 1128, 0), None);
    assert!(linked(&mem, p(Dim::Nether, 125, 0)).is_some());
    assert!(linked(&mem, p(Dim::Nether, 125 - 1, 0)).is_none());
    assert!(linked(&mem, p(Dim::Nether, 125 + 17, 0)).is_some());
}

#[test]
fn the_nearest_portal_in_the_square_is_the_one_linked() {
    let mut mem = PortalMemory::default();
    mem.remember(p(Dim::Nether, 110, 5), None);
    mem.remember(p(Dim::Nether, 101, 1), None);
    assert_eq!(linked(&mem, p(Dim::Overworld, 800, 0)), Some(p(Dim::Nether, 101, 1)));
    assert_eq!(arrival(&PortalMemory::default(), p(Dim::Overworld, 800, 0)), Some(p(Dim::Nether, 100, 0)));
}

#[test]
fn a_portal_never_crossed_is_the_way_home_when_the_server_would_pick_the_origin() {
    let origin = p(Dim::Overworld, 800, 0);
    let mut mem = PortalMemory::default();
    mem.remember(origin, None);
    let q = p(Dim::Nether, 108, 0);
    mem.remember(q, None);
    assert_eq!(return_plan(&mem, p(Dim::Nether, 130, 0), origin), Some(Return::Known(q)));
}

#[test]
fn the_way_home_is_built_at_an_eighth_when_nothing_leads_there() {
    let origin = p(Dim::Overworld, 800, 0);
    let mut t = Mock::new(p(Dim::Nether, 140, 30), 12, vec![origin]);
    t.origin = Some(origin);
    let home = return_home(&mut t).unwrap();
    assert_eq!((t.built, t.obsidian), (1, 2));
    assert_eq!(home, origin);
    assert_eq!(t.mem.portals.len(), 2);
}

#[test]
fn the_way_home_needs_ten_obsidian_before_anything_is_walked() {
    let origin = p(Dim::Overworld, 800, 0);
    let mut t = Mock::new(p(Dim::Nether, 140, 30), 9, vec![origin]);
    t.origin = Some(origin);
    assert!(return_home(&mut t).is_err());
    assert_eq!(t.built, 0);
}

#[test]
fn a_known_or_visible_portal_is_used_instead_of_building() {
    let origin = p(Dim::Overworld, 800, 0);
    let exit = p(Dim::Nether, 100, 0);
    let mut t = Mock::new(p(Dim::Nether, 160, 0), 0, vec![origin, exit]);
    t.origin = Some(origin);
    t.mem.crossed(origin, exit);
    assert_eq!(return_home(&mut t).unwrap(), origin);
    // not in the memory, but standing where the server would look
    let mut t = Mock::new(p(Dim::Nether, 160, 0), 0, vec![origin, p(Dim::Nether, 105, 0)]);
    t.origin = Some(origin);
    assert_eq!(return_home(&mut t).unwrap(), origin);
    assert_eq!(t.built, 0);
}

#[test]
fn crossing_the_overworld_builds_two_portals_then_reuses_them() {
    let start = p(Dim::Overworld, 0, 0);
    let mut t = Mock::new(start, 20, vec![]);
    let arrived = nether_crossing(&mut t, (1600, -800), 136).unwrap();
    assert_eq!((t.built, t.obsidian), (2, 0));
    assert_eq!(arrived.dim, Dim::Overworld);
    assert!((arrived.at.x - 1600).abs() <= 8 && (arrived.at.z + 800).abs() <= 8);
    // the way back to the start is known, and so is the exit: a second trip builds nothing
    t.place = start;
    assert_eq!(obsidian_needed(&t.mem, start, (1600, -800), 136), 0);
    nether_crossing(&mut t, (1600, -800), 136).unwrap();
    assert_eq!(t.built, 2);
}

#[test]
fn a_short_stock_stops_the_shortcut_before_the_nether() {
    let mut t = Mock::new(p(Dim::Overworld, 0, 0), 15, vec![]);
    let e = nether_crossing(&mut t, (1600, 0), 136).unwrap_err();
    assert!(e.to_string().contains("20 obsidian"), "{e}");
    assert_eq!((t.built, t.walked), (0, 0));
}

#[test]
fn only_the_missing_end_is_paid_for() {
    let start = p(Dim::Overworld, 0, 0);
    let mut mem = PortalMemory::default();
    assert_eq!(obsidian_needed(&mem, start, (1600, 0), 136), 20);
    mem.remember(p(Dim::Overworld, 20, 10), None);
    assert_eq!(obsidian_needed(&mem, start, (1600, 0), 136), 10);
}
