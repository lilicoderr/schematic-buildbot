//! Conservative guesses that a place is somebody's, for builds made of natural-looking
//! blocks. They only ever refuse digging, and they are guesses: see the tests for the limits.

use super::ground::{liquid, passable};
use super::safety::{View, SIDES};
use crate::world::{BlockPos, Face};

/// How far (sideways, up and down) a sign of people shields the ground.
const REACH: i32 = 6;
const HEIGHT: i32 = 4;
/// The largest inside of a room, per direction.
const ROOM: i32 = 7;
/// Cells of a room's shell that may be open (a doorway, a window).
const HOLES: u32 = 3;

/// Blocks that mean people live or farm here.
pub fn sign_of_people(name: &str) -> bool {
    const EXACT: [&str; 10] = [
        "farmland", "dirt_path", "wheat", "carrots", "potatoes", "beetroots", "melon_stem", "pumpkin_stem",
        "attached_melon_stem", "attached_pumpkin_stem",
    ];
    const PARTS: [&str; 4] = ["torch", "_door", "glass", "chest"];
    EXACT.contains(&name) || name.ends_with("_bed") || PARTS.iter().any(|p| name.contains(p))
}

fn empty(view: &View, p: BlockPos) -> bool {
    view(p).is_some_and(|n| passable(n) && !liquid(n))
}

fn shifted(p: BlockPos, x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(p.x + x, p.y + y, p.z + z)
}

/// Whether `p` is part of a flat wall one block thick: a 3x3 patch of one block, open on
/// both sides.
fn thin_wall(view: &View, p: BlockPos) -> bool {
    let Some(name) = view(p).filter(|n| !passable(n) && !n.ends_with("_leaves") && !super::protect::stone_like(n)) else { return false };
    [(1, 0), (0, 1)].into_iter().any(|(ax, az)| {
        let sheet = |c: BlockPos| {
            view(c) == Some(name) && empty(view, shifted(c, az, 0, ax)) && empty(view, shifted(c, -az, 0, -ax))
        };
        sheet(p)
            && (-2..=0).any(|u: i32| {
                (-2..=0).any(|v: i32| {
                    (0..3).all(|i| (0..3).all(|j| sheet(shifted(p, ax * (u + i), v + j, az * (u + i)))))
                })
            })
    })
}

/// How many empty cells follow `c` in one direction, if something solid ends them in time.
fn run_to_wall(view: &View, c: BlockPos, d: (i32, i32, i32)) -> Option<i32> {
    for n in 1..=ROOM {
        let q = shifted(c, d.0 * n, d.1 * n, d.2 * n);
        if !empty(view, q) {
            return view(q).map(|_| n - 1);
        }
    }
    None
}

/// Whether the empty cell `c` lies in a box shaped room: all air, closed but for a few holes.
fn room(view: &View, c: BlockPos, own: &dyn Fn(BlockPos) -> bool) -> bool {
    if !empty(view, c) {
        return false;
    }
    let span = |a, b| Some((-run_to_wall(view, c, a)?, run_to_wall(view, c, b)?));
    let (Some(x), Some(y), Some(z)) =
        (span((-1, 0, 0), (1, 0, 0)), span((0, -1, 0), (0, 1, 0)), span((0, 0, -1), (0, 0, 1)))
    else {
        return false;
    };
    let size = |s: (i32, i32)| s.1 - s.0 + 1;
    if size(x) < 2 || size(y) < 2 || size(z) < 2 || size(x) * size(z) < 6 || [x, y, z].into_iter().any(|s| size(s) > ROOM) {
        return false;
    }
    let mut holes = 0;
    // a shell of stone-like ground alone is not a room (owner's rule: it is ordinary ground)
    let mut shell_built = false;
    for dx in x.0 - 1..=x.1 + 1 {
        for dy in y.0 - 1..=y.1 + 1 {
            for dz in z.0 - 1..=z.1 + 1 {
                let out = [(dx, x), (dy, y), (dz, z)].iter().filter(|(d, s)| *d < s.0 || *d > s.1).count();
                let at = shifted(c, dx, dy, dz);
                let open = empty(view, at);
                if out == 0 && !open {
                    return false;
                }
                // a shell the bot built itself is its own shelter, not somebody's room
                if out > 0 && !open && own(at) {
                    return false;
                }
                if out > 0 && !open && view(at).is_some_and(|n| !super::protect::stone_like(n)) {
                    shell_built = true;
                }
                holes += u32::from(out == 1 && open);
            }
        }
    }
    shell_built && holes <= HOLES
}

/// Why the ground at `p` looks like somebody's place; `None` if nothing says so.
/// `own` marks the bot's own blocks, which say nothing.
pub fn built_near(view: &View, own: &dyn Fn(BlockPos) -> bool, p: BlockPos) -> Option<&'static str> {
    built_near_with(view, own, p, &|_| true)
}

/// Side length of the blocks of space [`built_near_with`] asks about.
pub const CELL: i32 = 4;

/// [`built_near`], asking `has_sign((x, y, z))` whether the `CELL`-sized block of space with
/// that index (coordinates divided by `CELL`, rounded down) holds any [`sign_of_people`]
/// at all; blocks that say no are skipped, which saves most of the lookups.
pub fn built_near_with(
    view: &View,
    own: &dyn Fn(BlockPos) -> bool,
    p: BlockPos,
    has_sign: &dyn Fn((i32, i32, i32)) -> bool,
) -> Option<&'static str> {
    let cells = |lo: i32, hi: i32| lo.div_euclid(CELL)..=hi.div_euclid(CELL);
    for cx in cells(p.x - REACH, p.x + REACH) {
        for cy in cells(p.y - HEIGHT, p.y + HEIGHT) {
            for cz in cells(p.z - REACH, p.z + REACH) {
                if !has_sign((cx, cy, cz)) {
                    continue;
                }
                for x in (cx * CELL).max(p.x - REACH)..=(cx * CELL + CELL - 1).min(p.x + REACH) {
                    for y in (cy * CELL).max(p.y - HEIGHT)..=(cy * CELL + CELL - 1).min(p.y + HEIGHT) {
                        for z in (cz * CELL).max(p.z - REACH)..=(cz * CELL + CELL - 1).min(p.z + REACH) {
                            let q = BlockPos::new(x, y, z);
                            if view(q).is_some_and(sign_of_people) && !own(q) {
                                return Some("signs of people nearby");
                            }
                        }
                    }
                }
            }
        }
    }
    let around = std::iter::once(p).chain(SIDES.iter().map(|&s| p.offset(s)));
    for q in around {
        if !own(q) && thin_wall(view, q) {
            return Some("a flat wall");
        }
        // a line from one cell may leave through the doorway; its neighbours' lines do not
        if empty(view, q) && (room(view, q, own) || Face::HORIZONTAL.iter().any(|&s| room(view, q.offset(s), own))) {
            return Some("a room");
        }
    }
    None
}
