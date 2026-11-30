//! Inside the stronghold: walking the corridors to the portal room, then putting an eye into
//! every empty frame. Frames are found in the loaded chunks, so a room seen from afar is
//! walked to as soon as a safe route exists. Infested blocks are never broken here: routes use
//! open cells only.

use super::body::StrongBody;
use super::eyes::EYE;
use crate::nav::Cell;
use crate::survival::act::error::{fail, Result};
use crate::survival::nether::hazard::{pos, safe_stand};
use super::dig::{never_dug, settle};
use crate::survival::act::terrain::is_passable;
use crate::survival::nether::world::{is_fluid, is_gravity};
use std::collections::{HashMap, VecDeque};
use crate::survival::nether::route::{closest, route};
use crate::survival::nether::search::scan;
use crate::survival::nether::world::View;

/// Doors seen as open air, so routes plan through them; [`walk`] opens or breaks each one in
/// turn. Stairs and slabs need no help: the Nether route accepts them as floor.
pub struct Doors<'a>(pub &'a dyn View);

pub fn is_door(name: &str) -> bool {
    name.ends_with("_door")
}

impl View for Doors<'_> {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        self.0.block(p).map(|n| if is_door(n) { "air" } else { n })
    }

    fn fluid_level(&self, p: BlockPos) -> Option<u8> {
        self.0.fluid_level(p)
    }
}

/// Walk a route that may pass doors: wooden ones are opened by hand, iron ones are broken.
pub fn walk(body: &mut dyn StrongBody, path: &[Cell]) -> Result<()> {
    let mut start = 0;
    for i in 1..path.len() {
        let door = pos(path[i]);
        let Some(name) = body.block(door).filter(|n| is_door(n)) else { continue };
        if i - 1 > start {
            body.walk(&path[start..i])?;
        }
        if name.starts_with("iron") {
            body.dig(door)?;
        } else {
            body.open_door(door)?;
        }
        start = i - 1;
    }
    body.walk(&path[start..])
}
use crate::world::{BlockPos, Face, Vec3};
use std::collections::HashSet;

pub const FRAME: &str = "end_portal_frame";
/// Frames of a complete portal, and portal blocks it makes (3 by 3).
pub const FRAME_COUNT: usize = 12;
pub const PORTAL_BLOCKS: usize = 9;
/// Top of a frame above its base, in blocks (13 / 16).
const FRAME_TOP: f64 = 0.8125;
/// Longest reach to a frame centre from the eyes.
const REACH: f64 = 4.0;
const EYE_HEIGHT: f64 = 1.62;
/// Tries per frame, and ticks to wait for the server's answer on each.
const TRIES: u32 = 3;
const SETTLE_TICKS: u32 = 10;
/// Legs of one corridor search.
pub const MAX_LEGS: u32 = 60;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frames {
    pub all: Vec<BlockPos>,
    pub empty: Vec<BlockPos>,
}

/// The frames within 48 blocks and 24 levels of `at`, and which of them lack an eye.
pub fn survey(body: &dyn StrongBody, at: Cell) -> Frames {
    let found = scan(body, at, 48, (at.1 - 24, at.1 + 24), &|_, n| n == FRAME);
    let empty = found.iter().copied().filter(|&p| body.frame_eye(p) == Some(false)).collect();
    Frames { all: found, empty }
}

/// A standable cell with unloaded blocks two cells away (a standable cell has all its
/// neighbours loaded): where the known corridors end.
pub fn is_frontier(v: &dyn View, c: Cell) -> bool {
    let p = pos(c);
    safe_stand(v, c)
        && [0, 1].into_iter().any(|dy| {
            [(2, 0), (-2, 0), (0, 2), (0, -2)].into_iter().any(|(dx, dz)| v.block(BlockPos::new(p.x + dx, p.y + dy, p.z + dz)).is_none())
        })
}

/// The route to the nearest frontier cell that was not visited yet.
pub fn next_frontier(v: &dyn View, from: Cell, seen: &HashSet<Cell>) -> Option<Vec<Cell>> {
    let doors = Doors(v);
    route(&doors, from, &|c| c != from && !seen.contains(&c) && is_frontier(&doors, c))
}

/// Walk corridors until frames are loaded and a route to one exists. Returns the frames.
pub fn find_room(body: &mut dyn StrongBody) -> Result<Frames> {
    let mut seen: HashSet<Cell> = HashSet::new();
    for _ in 0..MAX_LEGS {
        let here = body.cell();
        let frames = survey(&*body, here);
        if !frames.all.is_empty() {
            return Ok(frames);
        }
        seen.insert(here);
        let Some(leg) = next_frontier(&*body, here, &seen) else { return fail("no corridor left to explore") };
        if let Some(&last) = leg.last() {
            seen.insert(last);
        }
        walk(body, &leg)?;
    }
    fail("the portal room was not found in time")
}

fn centre_top(frame: BlockPos) -> Vec3 {
    Vec3::new(f64::from(frame.x) + 0.5, f64::from(frame.y) + FRAME_TOP, f64::from(frame.z) + 0.5)
}

/// Whether eyes at a standing cell reach the top of `frame`.
pub fn reaches(c: Cell, frame: BlockPos) -> bool {
    let eye = Vec3::new(f64::from(c.0) + 0.5, f64::from(c.1) + EYE_HEIGHT, f64::from(c.2) + 0.5);
    eye.dist(centre_top(frame)) <= REACH
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fill {
    pub placed: u32,
    pub still_empty: Vec<BlockPos>,
    /// End portal blocks seen afterwards; [`PORTAL_BLOCKS`] means the portal is open.
    pub portal_blocks: usize,
    /// Where the bot stood when it began to dig in (the way back to the room).
    pub dive: Option<Cell>,
}

impl Fill {
    pub fn open(&self) -> bool {
        self.still_empty.is_empty() && self.portal_blocks >= PORTAL_BLOCKS
    }
}

/// Most legs and digs of one approach to a frame.
const APPROACH_STEPS: u32 = 120;

fn dist2(c: Cell, p: BlockPos) -> i64 {
    let (dx, dy, dz) = (i64::from(c.0 - p.x), i64::from(c.1 - p.y), i64::from(c.2 - p.z));
    dx * dx + dy * dy + dz * dz
}

fn is_air(n: &str) -> bool {
    matches!(n, "air" | "cave_air" | "void_air")
}

/// The shortest way (at the bot's level, falling to the floor of a hole it opens) to a cell that
/// reaches `frame`, through any block that may be broken: never frames, infested blocks, fluids,
/// gravity blocks or what is not loaded. `None` when walls of those close it in.
fn dig_path(v: &dyn View, start: Cell, frame: BlockPos) -> Option<Vec<Cell>> {
    let mut came: HashMap<Cell, Cell> = HashMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(cur) = queue.pop_front() {
        if reaches(cur, frame) {
            let mut path = vec![cur];
            let mut here = cur;
            while here != start {
                here = came[&here];
                path.push(here);
            }
            path.reverse();
            return Some(path);
        }
        if came.len() > 20_000 {
            return None;
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (cur.0 + dx, start.1, cur.2 + dz);
            if (next.0 - start.0).abs().max((next.2 - start.2).abs()) > 56 || came.contains_key(&next) {
                continue;
            }
            let free = |y: i32| match v.block(BlockPos::new(next.0, y, next.2)) {
                Some(n) => !is_fluid(n) && !is_gravity(n) && never_dug(n).is_none(),
                None => false,
            };
            if free(next.1) && free(next.1 + 1) && free(next.1 + 2) && settle(v, next.0, next.2, next.1) == Ok(next.1) {
                came.insert(next, cur);
                queue.push_back(next);
            }
        }
    }
    None
}

/// Get within reach of `frame`: by the full route when there is one (it looks 40 blocks around,
/// the survey 48), else in legs to the reachable cell nearest the frame, and where that is a
/// wall, by digging a step toward it. Never breaks frames or infested blocks (`never_dug`).
pub fn approach(body: &mut dyn StrongBody, frame: BlockPos) -> Result<bool> {
    for _ in 0..APPROACH_STEPS {
        let here = body.cell();
        if reaches(here, frame) {
            return Ok(true);
        }
        if let Some(path) = route(&Doors(&*body), here, &|c| reaches(c, frame)) {
            walk(body, &path)?;
            continue;
        }
        if let Some(leg) = closest(&Doors(&*body), here, &|c| dist2(c, frame)) {
            walk(body, &leg)?;
            continue;
        }
        // walled off: dig along the shortest way through what may be broken
        let Some(path) = dig_path(&*body, here, frame) else { return Ok(false) };
        for pair in path.windows(2) {
            let next = pair[1];
            for y in [next.1 + 1, next.1] {
                let at = BlockPos::new(next.0, y, next.2);
                if body.block(at).is_some_and(|n| !is_air(n) && !is_passable(n)) {
                    body.dig(at)?;
                }
            }
            let low = settle(&*body, next.0, next.2, next.1).unwrap_or(next.1);
            let mut leg = vec![body.cell(), next];
            if low < next.1 {
                leg.push((next.0, low, next.2));
            }
            body.walk(&leg)?;
            if low < next.1 {
                break;
            }
        }
    }
    Ok(reaches(body.cell(), frame))
}

fn put_eye(body: &mut dyn StrongBody, frame: BlockPos) -> Result<bool> {
    for _ in 0..TRIES {
        let here = body.cell();
        if !reaches(here, frame) && !approach(body, frame)? {
            return Ok(false);
        }
        body.use_on(EYE, frame, Face::Up, centre_top(frame))?;
        for _ in 0..SETTLE_TICKS {
            if body.frame_eye(frame) == Some(true) {
                return Ok(true);
            }
            body.pass(1)?;
        }
    }
    Ok(body.frame_eye(frame) == Some(true))
}

/// Put an eye into every empty frame near the bot and check that the portal came up.
pub fn fill_frames(body: &mut dyn StrongBody) -> Result<Fill> {
    let start = survey(&*body, body.cell());
    if start.all.is_empty() {
        return fail("no end portal frames in reach");
    }
    let mut empty = start.empty;
    let need = empty.len() as i32;
    if body.count(EYE) < need {
        return fail(format!("{need} eyes are needed but only {} are carried", body.count(EYE)));
    }
    let mut fill = Fill::default();
    let mut tried: HashSet<BlockPos> = HashSet::new();
    // frames at the edge of the survey come into view as the bot walks: survey again until
    // nothing new is empty
    while !empty.is_empty() {
        let here = body.cell();
        empty.sort_by_key(|p| (p.x - here.0).abs() + (p.z - here.2).abs());
        for frame in empty {
            tried.insert(frame);
            if put_eye(body, frame)? {
                fill.placed += 1;
            }
        }
        empty = survey(&*body, body.cell()).empty.into_iter().filter(|p| !tried.contains(p)).collect();
    }
    body.pass(10)?;
    let after = survey(&*body, body.cell());
    fill.still_empty = after.empty;
    fill.portal_blocks = body.find(&["end_portal"], 64).len();
    Ok(fill)
}
