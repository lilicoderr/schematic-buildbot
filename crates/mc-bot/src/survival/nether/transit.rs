//! Getting somewhere through portals: build the way home when none is known, and cross the
//! Overworld through the Nether (1 block there is 8 here) ending near a target such as the
//! stronghold estimate. The flows run on [`Transit`]; `Traveller` is the live one.
//! `nether_crossing` is what the stronghold stage calls (docs/DRAGON_PLAN.md).
//! **Not live-tested.**

use super::dimension::Dim;
use super::live::Traveller;
use super::portal_build::find_site;
use super::memory::{return_plan, Place, PortalMemory, Return};
use super::portal_link::{exit_to, obsidian_for, Exit};
use crate::survival::act::error::{fail, Result};
use crate::world::BlockPos;

/// How near a portal the bot walks before stepping in.
const APPROACH: i32 = 3;
/// A portal seen within this many blocks is used instead of building another beside it.
const REUSE: i32 = 16;
/// A known Overworld portal within this many blocks is walked to as the way into the Nether.
const ENTRY_WALK: i32 = 64;
/// How far from the origin portal the way home may land: the Overworld search square.
pub const HOME_SLACK: i32 = 136;

/// What the flows need from a body that can change dimension.
pub trait Transit {
    fn here(&self) -> Place;
    fn count(&self, item: &str) -> i32;
    fn memory(&self) -> &PortalMemory;
    /// The portal the trip entered the Nether by (the way home leads there).
    fn origin(&self) -> Option<Place>;
    /// Walk to within `within` blocks (horizontally) of `at`, bridging gaps on the way.
    fn travel_near(&mut self, at: BlockPos, within: i32) -> Result<()>;
    /// Build and light a portal on clear ground near the bot; one of its portal blocks.
    fn build_portal(&mut self) -> Result<BlockPos>;
    /// A lit portal block in sight within `radius` blocks.
    fn portal_nearby(&self, radius: i32) -> Option<BlockPos>;
    /// Step through the portal with a block at `portal`; where the bot stands afterwards.
    /// Both ends are recorded in the memory.
    fn cross(&mut self, portal: BlockPos) -> Result<Place>;
}

fn near(a: BlockPos, b: BlockPos, slack: i32) -> bool {
    (a.x - b.x).abs() <= slack && (a.z - b.z).abs() <= slack
}

fn need_obsidian<T: Transit>(t: &T, builds: u32) -> Result<()> {
    let (need, have) = (obsidian_for(builds), t.count("obsidian"));
    if have < need { fail(format!("need {need} obsidian for {builds} portal(s), have {have}")) } else { Ok(()) }
}

/// Walk to the portal (or build one at the spot) and step through; where the bot arrives.
fn step_into<T: Transit>(t: &mut T, exit: Exit) -> Result<Place> {
    let portal = match exit {
        Exit::Known(p) => {
            t.travel_near(p.at, APPROACH)?;
            p.at
        }
        Exit::Build { at, .. } => {
            t.travel_near(at, APPROACH)?;
            // one that is already standing here would be linked: no duplicate beside it
            match t.portal_nearby(REUSE) {
                Some(p) => p,
                None => {
                    need_obsidian(t, 1)?;
                    t.build_portal()?
                }
            }
        }
    };
    t.cross(portal)
}

/// Go back to where the trip entered the Nether: through a portal known to lead there, or a
/// new one built at the origin's coordinates scaled by 1/8 (the server links it to the origin).
pub fn return_home<T: Transit>(t: &mut T) -> Result<Place> {
    let Some(origin) = t.origin() else { return fail("no origin portal is known") };
    let Some(plan) = return_plan(t.memory(), t.here(), origin) else { return fail("the way home does not start in this dimension") };
    let exit = match plan {
        Return::Known(p) => Exit::Known(p),
        Return::Build { dim, at } => Exit::Build { dim, at },
    };
    let arrived = step_into(t, exit)?;
    if arrived.dim != origin.dim || !near(arrived.at, origin.at, HOME_SLACK) {
        return fail(format!("came out at {:?}, not near the origin {:?}", arrived.at, origin.at));
    }
    Ok(arrived)
}

/// Obsidian to carry when setting out through the Nether to `target` (Overworld x, z): 10 for
/// each portal that has to be built (the way in unless one is known near, the way out unless a
/// known one would end near the target).
pub fn obsidian_needed(mem: &PortalMemory, start: Place, target: (i32, i32), slack: i32) -> i32 {
    let entry = mem.nearest(Dim::Overworld, start.at).is_some_and(|p| near(p.place.at, start.at, ENTRY_WALK));
    let dest = Place { dim: Dim::Overworld, at: BlockPos::new(target.0, start.at.y, target.1) };
    let from = Place { dim: Dim::Nether, at: BlockPos::new(start.at.x.div_euclid(8), start.at.y, start.at.z.div_euclid(8)) };
    let out = matches!(exit_to(mem, from, dest, slack), Some(Exit::Known(_)));
    obsidian_for(u32::from(!entry) + u32::from(!out))
}

/// Cross the Overworld through the Nether to `target` (Overworld x, z) and arrive within
/// `slack` blocks of it: enter the Nether (a known or visible portal, else build one), walk to
/// target/8, and leave by a known portal that ends near the target, else one built there.
/// Stocks are checked before the first step, so the bot never ends up stuck in the Nether.
pub fn nether_crossing<T: Transit>(t: &mut T, target: (i32, i32), slack: i32) -> Result<Place> {
    let start = t.here();
    if start.dim != Dim::Overworld {
        return fail("the shortcut starts in the Overworld");
    }
    let need = obsidian_needed(t.memory(), start, target, slack);
    if t.count("obsidian") < need {
        return fail(format!("need {need} obsidian before entering the Nether, have {}", t.count("obsidian")));
    }
    let known = t.memory().nearest(Dim::Overworld, start.at).filter(|p| near(p.place.at, start.at, ENTRY_WALK));
    let entry = match (known, t.portal_nearby(REUSE)) {
        (_, Some(p)) => Exit::Known(Place { dim: Dim::Overworld, at: p }),
        (Some(p), None) => Exit::Known(p.place),
        (None, None) => Exit::Build { dim: Dim::Overworld, at: start.at },
    };
    let in_nether = step_into(t, entry)?;
    if in_nether.dim != Dim::Nether {
        return fail("the portal did not lead to the Nether");
    }
    let dest = Place { dim: Dim::Overworld, at: BlockPos::new(target.0, start.at.y, target.1) };
    let Some(exit) = exit_to(t.memory(), in_nether, dest, slack) else { return fail("no way out of the Nether planned") };
    let arrived = step_into(t, exit)?;
    if arrived.dim != Dim::Overworld || !near(arrived.at, dest.at, slack) {
        return fail(format!("came out at {:?}, not within {slack} of {target:?}", arrived.at));
    }
    Ok(arrived)
}

/// Cobblestone carried for the temporary steps of the frame build.
const TEMP: &str = "cobblestone";

impl Transit for super::live::Traveller {
    fn here(&self) -> Place {
        let c = self.fighter.hands.cell();
        Place { dim: self.dim, at: BlockPos::new(c.0, c.1, c.2) }
    }

    fn count(&self, item: &str) -> i32 {
        self.fighter.hands.count_of(item)
    }

    fn memory(&self) -> &PortalMemory {
        &self.memory
    }

    fn origin(&self) -> Option<Place> {
        self.origin
    }

    fn travel_near(&mut self, at: BlockPos, within: i32) -> Result<()> {
        let y = self.fighter.hands.cell().1;
        let arrived = move |c: crate::nav::Cell| (c.0 - at.x).abs() <= within && (c.2 - at.z).abs() <= within;
        let done = super::travel::travel_until(&mut self.fighter, (at.x, y, at.z), &arrived, &mut super::travel::no_guard);
        self.poll()?;
        done
    }

    fn build_portal(&mut self) -> Result<BlockPos> {
        use super::obsidian::{lit_state, Lit};
        let body = &mut self.fighter;
        let me = super::body::NetherBody::cell(&*body);
        let Some(f) = find_site(&*body, me, 16) else { return fail("no clear flat site for the portal") };
        super::run::build_portal(body, &f, TEMP)?;
        if lit_state(&*body, &f) != Lit::Lit {
            return fail("the interior did not turn into portal blocks");
        }
        Ok(f.at(1, 1, 0))
    }

    fn portal_nearby(&self, radius: i32) -> Option<BlockPos> {
        self.fighter.hands.find_blocks(&["nether_portal"], radius, 1).first().copied()
    }

    fn cross(&mut self, portal: BlockPos) -> Result<Place> {
        let dim = Traveller::cross(self, portal)?;
        let c = self.fighter.hands.cell();
        Ok(Place { dim, at: BlockPos::new(c.0, c.1, c.2) })
    }
}
