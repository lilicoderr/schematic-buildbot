//! The live connection: tracking the dimension, going through portals and gathering there.
//! **Never run against a real server yet** (see docs/PROGRESS.md for the test steps).

use super::crossing::{Act, Crossing};
use super::dimension::{parse_login, parse_respawn, Dim, CB_RESPAWN, PROTOCOL};
use super::materials::NetherGather;
use super::memory::{Place, PortalMemory};
use super::run;
use super::world::is;
use crate::nav::Cell;
use crate::survival::act::error::{fail, Result};
use crate::survival::act::ids;
use crate::survival::combat::fighter::Fighter;
use crate::survival::combat::wire::{self, CB_LOGIN};
use crate::survival::moves::clutch::Dim as ClutchDim;
use crate::world::BlockPos;
use std::time::{Duration, Instant};

/// Combat's packets (the bridge driver and the ghast watch need them) and the dimension ones.
const WATCH: &[i32] = &[CB_LOGIN, CB_RESPAWN, 1, 31, 32, 46, 47, 60, 66, 88, 90, 112];
fn tick() -> Duration {
    crate::tick::tick()
}

fn tapped() -> &'static [i32] {
    static ALL: std::sync::OnceLock<Vec<i32>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| ids::TAPPED.iter().chain(wire::TAPPED).chain(WATCH).copied().collect())
}

pub struct Traveller {
    /// The one live body: hands plus the mob tracker and the bridge driver.
    pub fighter: Fighter,
    pub dim: Dim,
    pub memory: PortalMemory,
    /// The portal the trip left by (set when entering the Nether): the way home leads there.
    pub origin: Option<Place>,
}

impl Traveller {
    pub fn join(addr: &str, host: &str, port: u16, name: &str, memory: PortalMemory) -> Result<Self> {
        debug_assert_eq!(PROTOCOL, ids::PROTOCOL);
        let fighter = Fighter::join_with(addr, host, port, name, tapped(), WATCH)?;
        let mut t = Traveller { fighter, dim: Dim::Other, memory, origin: None };
        t.poll()?;
        if t.dim == Dim::Other {
            return fail("the server did not name a vanilla dimension");
        }
        Ok(t)
    }

    /// Read the dimension packets that arrived. A respawn empties everything known about the
    /// old world; call this after every single packet while a change can happen.
    pub fn poll(&mut self) -> Result<()> {
        self.fighter.sense();
        while let Some((id, mut body)) = self.fighter.dim_packets.pop_front() {
            let dim = match id {
                CB_LOGIN => parse_login(&mut body),
                CB_RESPAWN => {
                    // the chunk store was already cleared in stream order by the client
                    self.fighter.hands.drops.items.clear();
                    self.fighter.hands.inv.open = None;
                    self.fighter.tracker = Default::default();
                    parse_respawn(&mut body)
                }
                _ => continue,
            };
            let Some(dim) = dim else { return fail("unreadable dimension packet") };
            self.dim = dim;
            self.fighter.dim = match dim {
                Dim::Nether => ClutchDim::Nether,
                Dim::End => ClutchDim::End,
                _ => ClutchDim::Overworld,
            };
        }
        Ok(())
    }

    /// Handle packets one at a time for `dur`.
    fn pace(&mut self, dur: Duration) -> Result<()> {
        let end = Instant::now() + dur;
        while Instant::now() < end {
            self.fighter.hands.pump()?;
            self.poll()?;
        }
        Ok(())
    }

    fn inside(&self) -> bool {
        let c = self.fighter.hands.cell();
        is(&self.fighter.hands, BlockPos::new(c.0, c.1, c.2), "nether_portal")
    }

    fn walk_where(&mut self, goal: &dyn Fn(Cell) -> bool) -> Result<()> {
        run::go(&mut self.fighter, goal)?;
        self.poll()
    }

    /// Go through the portal that has a block at `portal`.
    pub fn cross(&mut self, portal: BlockPos) -> Result<Dim> {
        if !is(&self.fighter.hands, portal, "nether_portal") {
            return fail("there is no lit portal there");
        }
        let from = self.dim;
        let mut crossing = Crossing::new(from);
        // the lowest portal block of that column is where the feet go
        let mut foot = portal;
        for _ in 0..21 {
            if is(&self.fighter.hands, foot.below(), "nether_portal") {
                foot = foot.below();
            }
        }
        for _ in 0..1000 {
            let inside = self.dim == from && self.inside();
            match crossing.tick(self.dim, inside) {
                Act::StayOut if inside => {
                    let view = &self.fighter.hands;
                    let out = super::route::route(view, view.cell(), &|c| !is(view, super::hazard::pos(c), "nether_portal"));
                    let Some(path) = out else { return fail("no safe way out of the portal") };
                    super::body::NetherBody::walk(&mut self.fighter.hands, &path)?;
                }
                Act::StayOut => self.pace(tick())?,
                Act::WalkIn => self.walk_where(&|c| c == (foot.x, foot.y, foot.z))?,
                Act::Hold => {
                    self.fighter.hands.client.send_pos_look(true)?;
                    self.pace(tick())?;
                }
                Act::Arrived(dim) => {
                    let entry = Place { dim: from, at: foot };
                    // the portal the trip started by is where the way home has to lead
                    if from == Dim::Overworld && dim == Dim::Nether {
                        self.origin = Some(entry);
                    } else if dim == Dim::Overworld {
                        self.origin = None;
                    }
                    self.arrive(entry)?;
                    return Ok(dim);
                }
                Act::Fail(why) => return fail(why),
            }
        }
        fail("the portal crossing took too long")
    }

    /// Wait for the new world, remember both ends and step out of the exit portal.
    fn arrive(&mut self, entry: Place) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(30);
        let exit = loop {
            self.pace(tick())?;
            let c = self.fighter.hands.cell();
            let found = self.fighter.hands.find_blocks(&["nether_portal"], 4, 1).first().copied();
            let floor = self.fighter.hands.block_name(BlockPos::new(c.0, c.1 - 1, c.2));
            if let (Some(p), Some(_)) = (found, floor) {
                break p;
            }
            if Instant::now() >= end {
                return fail("arrived, but the exit portal never loaded");
            }
        };
        self.memory.crossed(entry, Place { dim: self.dim, at: exit });
        // let the neighbouring chunks arrive before judging what is safe
        self.pace(Duration::from_secs(3))?;
        let view = &self.fighter.hands;
        let out = super::route::route(view, view.cell(), &|c| !is(view, super::hazard::pos(c), "nether_portal"));
        let Some(path) = out else { return fail("arrived; no safe step out of the portal, standing still") };
        super::body::NetherBody::walk(&mut self.fighter.hands, &path)
    }

    /// Walk to `target` in safe legs, bridging lava seas and ravines on the way (the body is
    /// the fighter) and answering fireballs between stretches.
    pub fn travel(&mut self, target: Cell) -> Result<()> {
        let done = super::travel::travel(&mut self.fighter, target, &mut super::travel::no_guard);
        self.poll()?;
        done
    }

    /// How to get home from where the bot stands now: a known portal, or a spot to build one at.
    pub fn way_home(&self) -> Option<super::memory::Return> {
        let c = self.fighter.hands.cell();
        let here = Place { dim: self.dim, at: BlockPos::new(c.0, c.1, c.2) };
        super::memory::return_plan(&self.memory, here, self.origin?)
    }

    /// One gathering task of the planner, in the Nether only.
    pub fn gather(&mut self, g: &NetherGather) -> Result<u32> {
        if self.dim != Dim::Nether {
            return fail("this task is done in the Nether");
        }
        let blocks: Vec<&str> = g.blocks.iter().map(String::as_str).collect();
        let broken = run::gather(&mut self.fighter, &blocks, &g.item, g.count);
        self.poll()?;
        broken
    }
}
