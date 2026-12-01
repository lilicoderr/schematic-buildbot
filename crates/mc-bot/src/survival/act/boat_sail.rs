//! A whole boat trip, in order: put the boat on the water, get in, row to the far shore, get
//! out, break the boat and take it back. Written against [`Wire`] so the packet sequence can be
//! tested without a server; [`super::boat_live`] is the real one.

use super::boat::*;
use crate::world::{look_at, Vec3, EYE_HEIGHT};
use mc_proto::buf::PacketBuf;
use std::io;

pub trait Wire {
    fn send(&mut self, id: i32, body: PacketBuf) -> io::Result<()>;
    /// One 50 ms client tick with the incoming packets applied.
    fn tick(&mut self) -> io::Result<()>;
    fn look(&mut self, at: Vec3) -> io::Result<()>;
    fn feet(&self) -> Vec3;
    /// Whether the block is water (a boat floats there).
    fn water(&self, x: i32, y: i32, z: i32) -> bool;
    /// Start watching for the boat that appears near `origin`.
    fn arm(&mut self, origin: Vec3);
    /// The watched boat: entity id and position.
    fn boat(&self) -> Option<(i32, Vec3)>;
    /// Whether the server has the bot in that boat.
    fn mounted(&self) -> bool;
    fn sneak(&mut self, on: bool) -> io::Result<()>;
    /// Walk to the boat item on the ground and pick it up.
    fn pick_up(&mut self) -> io::Result<()>;
    /// Err once the bot is dead or disconnected: then the boat is left where it is.
    fn alive(&self) -> io::Result<()> {
        Ok(())
    }
}

fn trouble<T>(why: &str) -> io::Result<T> {
    Err(io::Error::other(why.to_string()))
}

fn ticks(w: &mut dyn Wire, n: u32, until: &dyn Fn(&dyn Wire) -> bool) -> io::Result<bool> {
    for _ in 0..n {
        w.tick()?;
        if until(w) {
            return Ok(true);
        }
    }
    Ok(until(w))
}

/// Whether a boat can be put on the water cell (x, y, z): water with air above it, and water on
/// its four sides at the same level. The boat's box (about 1.4 blocks wide) then rests on water;
/// a click on the first water next to the bank puts the box over the bank, and the server refuses.
pub fn boat_cell(water: &dyn Fn(i32, i32, i32) -> bool, x: i32, y: i32, z: i32) -> bool {
    water(x, y, z)
        && !water(x, y + 1, z)
        && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(dx, dz)| water(x + dx, y, z + dz))
}

/// The surface of the water nearest the bot, within `reach` blocks, as the point to click.
fn spot(w: &dyn Wire, reach: i32, toward: (f64, f64)) -> Option<Vec3> {
    let f = w.feet();
    let (bx, by, bz) = (f.x.floor() as i32, f.y.floor() as i32, f.z.floor() as i32);
    let mut best: Option<(f64, Vec3)> = None;
    for dx in -reach..=reach {
        for dz in -reach..=reach {
            for y in (by - 2)..=by {
                let (x, z) = (bx + dx, bz + dz);
                if !boat_cell(&|x, y, z| w.water(x, y, z), x, y, z) {
                    continue;
                }
                let p = Vec3::new(f64::from(x) + 0.5, f64::from(y) + 0.88, f64::from(z) + 0.5);
                let away = (p.x - toward.0).hypot(p.z - toward.1);
                if p.horiz_dist(f) <= f64::from(reach) + 0.5 && best.is_none_or(|b| away < b.0) {
                    best = Some((away, p));
                }
            }
        }
    }
    best.map(|b| b.1)
}

fn place(w: &mut dyn Wire, toward: (f64, f64)) -> io::Result<(i32, Vec3)> {
    for seq in 1..=3 {
        let Some(at) = spot(w, 2, toward) else {
            return trouble("no water within reach to launch from");
        };
        w.arm(at);
        w.look(at)?;
        // the server takes the ray for the boat from the yaw and pitch sent with this use, not
        // from the last move: 0, 0 looks at the horizon and misses the water (no boat, item kept)
        let f = w.feet();
        let (yaw, pitch) = look_at(Vec3::new(f.x, f.y + EYE_HEIGHT, f.z), at);
        w.send(SB_USE_ITEM, use_item(seq, yaw, pitch))?;
        if ticks(w, 20, &|w| w.boat().is_some())? {
            return Ok(w.boat().expect("seen"));
        }
    }
    trouble("the boat did not appear")
}

fn board(w: &mut dyn Wire) -> io::Result<()> {
    for _ in 0..3 {
        let Some((id, at)) = w.boat() else {
            return trouble("the boat is gone");
        };
        w.look(Vec3::new(at.x, at.y + 0.3, at.z))?;
        w.send(SB_INTERACT, mount(id))?;
        if ticks(w, 20, &|w| w.mounted())? {
            return Ok(());
        }
    }
    trouble("could not get into the boat")
}

const SB_USE_ITEM: i32 = super::ids::SB_USE_ITEM;

/// Row from the boat's place to (tx, tz). Returns where the boat is left.
fn row(w: &mut dyn Wire, at: Vec3, tx: f64, tz: f64) -> io::Result<Vec3> {
    let mut sim = Sim::new(at.x, at.y, at.z, heading(at.x, at.z, tx, tz));
    let level = ((at.y - 0.5).floor()) as i32;
    let budget = ((at.horiz_dist(Vec3::new(tx, at.y, tz)) / 0.3) as u32 + 200).min(4000);
    let mut out = 0;
    for _ in 0..budget {
        let on = |x: f64, z: f64| w.water(x.floor() as i32, level, z.floor() as i32);
        let want = heading(sim.x, sim.z, tx, tz);
        let input = steer(sim.yaw, sim.rate, want);
        let moved = sim.step(input, &on);
        let here = Vec3::new(sim.x, sim.y, sim.z);
        w.send(SB_MOVE_VEHICLE, move_vehicle(&sim))?;
        w.send(SB_PADDLE_BOAT, paddle_boat(input))?;
        w.tick()?;
        out = if w.mounted() { 0 } else { out + 1 };
        if out > 3 {
            return trouble("knocked out of the boat");
        }
        if !moved && sim.speed() < 0.01 || here.horiz_dist(Vec3::new(tx, here.y, tz)) < 2.5 {
            return Ok(here);
        }
    }
    trouble("rowing timed out")
}

fn get_out(w: &mut dyn Wire) -> io::Result<()> {
    for _ in 0..3 {
        w.send(SB_PLAYER_INPUT, player_input(true))?;
        w.sneak(true)?;
        let out = ticks(w, 10, &|w| !w.mounted())?;
        w.sneak(false)?;
        w.send(SB_PLAYER_INPUT, player_input(false))?;
        if out {
            return Ok(());
        }
    }
    trouble("could not get out of the boat")
}

/// Break the boat with bare hands (it drops as an item) and pick it up.
fn take_back(w: &mut dyn Wire) -> io::Result<()> {
    for _ in 0..16 {
        let Some((id, at)) = w.boat() else { break };
        if at.horiz_dist(w.feet()) > 3.5 {
            return trouble("the boat is out of reach");
        }
        w.look(Vec3::new(at.x, at.y + 0.3, at.z))?;
        w.send(SB_INTERACT, hit(id))?;
        ticks(w, 10, &|w| w.boat().is_none())?;
    }
    if let Some((_, at)) = w.boat() {
        return trouble(&format!("the boat would not break (boat {at:?}, bot {:?})", w.feet()));
    }
    w.pick_up()
}

/// Get in and row toward (tx, tz). Returns where the boat is left.
fn trip(w: &mut dyn Wire, at: Vec3, tx: f64, tz: f64) -> io::Result<Vec3> {
    board(w)?;
    row(w, at, tx, tz)
}

/// The whole trip; the bot ends ashore with the boat back in its bag, or with a reason. Once the
/// boat is on the water it is taken back whatever the row did, unless the bot is dead or gone.
pub fn sail(w: &mut dyn Wire, tx: f64, tz: f64) -> io::Result<Vec3> {
    let (_, at) = place(w, (tx, tz))?;
    let rowed = trip(w, at, tx, tz);
    let out = if w.mounted() { get_out(w) } else { Ok(()) };
    w.alive()?;
    if w.mounted() {
        // still seated (could not get out): breaking the boat now would break the bot's own seat
        return out.and(rowed);
    }
    let back = take_back(w);
    let left = rowed?;
    out?;
    back?;
    Ok(left)
}
