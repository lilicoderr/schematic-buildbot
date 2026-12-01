//! Stepping through a lit portal with the live body: walk into the portal block, stand in it
//! until the server answers with a login or respawn packet naming the other dimension (the
//! [`Fighter`] reads it in `sense`), then wait for the new world's chunks. **Not live-tested.**

use super::body::{soft, Res};
use crate::survival::combat::fighter::Fighter;
use crate::survival::nether::body::NetherBody;
use crate::survival::nether::crossing::{Act, Crossing};
use crate::survival::nether::dimension::Dim;
use crate::survival::nether::hazard::pos;
use crate::survival::nether::route::route;
use crate::survival::nether::world::is;
use crate::survival::moves::clutch::Dim as ClutchDim;
use crate::world::BlockPos;
use std::time::{Duration, Instant};

fn tick() -> Duration {
    crate::tick::tick()
}
const PORTALS: &[&str] = &["nether_portal", "end_portal"];

fn lost<T>(r: crate::survival::act::error::Result<T>) -> Res<T> {
    r.map_err(|e| super::body::Fail::Lost(e.to_string()))
}

/// Take in packets for `dur`, following a dimension change as it arrives.
fn pace(f: &mut Fighter, dur: Duration) -> Res<()> {
    let end = Instant::now() + dur;
    while Instant::now() < end {
        lost(f.hands.pump())?;
        f.sense();
        follow_dimension(f);
    }
    Ok(())
}

/// Keep the combat layer's dimension in step with the server's.
fn follow_dimension(f: &mut Fighter) {
    let Some(dim) = f.world_dim else { return };
    f.dim = match dim {
        Dim::Nether => ClutchDim::Nether,
        Dim::End => ClutchDim::End,
        _ => ClutchDim::Overworld,
    };
}

fn in_portal(f: &Fighter) -> bool {
    let c = f.hands.cell();
    PORTALS.iter().any(|n| is(&f.hands, BlockPos::new(c.0, c.1, c.2), n))
}

/// Step into the portal block nearest the bot and arrive on the other side, standing clear of it.
pub fn cross(f: &mut Fighter) -> Res<()> {
    f.sense();
    let Some(from) = f.world_dim else { return soft("the dimension is not known yet") };
    let Some(at) = lost(Ok(f.hands.find_blocks(PORTALS, 6, 1)))?.first().copied() else { return soft("no lit portal within reach") };
    let mut foot = at;
    for _ in 0..21 {
        if PORTALS.iter().any(|n| is(&f.hands, foot.below(), n)) {
            foot = foot.below();
        }
    }
    let mut crossing = Crossing::new(from);
    for _ in 0..1000 {
        f.sense();
        follow_dimension(f);
        let now = f.world_dim.unwrap_or(from);
        let inside = now == from && in_portal(f);
        match crossing.tick(now, inside) {
            Act::StayOut if inside => step_out(f)?,
            Act::StayOut => pace(f, tick())?,
            Act::WalkIn => {
                let goal = (foot.x, foot.y, foot.z);
                let Some(path) = route(&f.hands, f.hands.cell(), &|c| c == goal) else { return soft("no safe way into the portal") };
                lost(NetherBody::walk(&mut f.hands, &path))?;
            }
            Act::Hold => {
                lost(f.hands.client.send_pos_look(true))?;
                pace(f, tick())?;
            }
            Act::Arrived(_) => return arrive(f),
            Act::Fail(why) => return soft(why),
        }
    }
    soft("the portal crossing took too long")
}

fn step_out(f: &mut Fighter) -> Res<()> {
    let out = route(&f.hands, f.hands.cell(), &|c| !PORTALS.iter().any(|n| is(&f.hands, pos(c), n)));
    let Some(path) = out else { return soft("no safe way out of the portal") };
    lost(NetherBody::walk(&mut f.hands, &path))
}

/// Wait for the new world around the feet, then leave the exit portal.
fn arrive(f: &mut Fighter) -> Res<()> {
    // the client emptied the chunk store in stream order at the respawn packet; clearing here
    // would wipe chunks that arrived in the same batch
    f.hands.drops.items.clear();
    f.hands.inv.open = None;
    f.tracker = Default::default();
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        pace(f, tick())?;
        let c = f.hands.cell();
        if f.hands.client.chunks.loaded() && f.hands.block_name(BlockPos::new(c.0, c.1 - 1, c.2)).is_some() {
            break;
        }
        if Instant::now() >= end {
            return soft("arrived, but the new world never loaded");
        }
    }
    // let the neighbouring chunks arrive before judging what is safe
    pace(f, Duration::from_secs(3))?;
    if in_portal(f) {
        step_out(f)?;
    }
    Ok(())
}
