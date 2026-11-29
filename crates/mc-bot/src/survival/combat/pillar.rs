//! Plan B, pillar: jump and place a block under the bot's own feet to rise out of melee reach
//! (the bot always stands on blocks, never hovers). Against archers it rises two blocks and
//! wraps the top into an air box: ledge blocks, the four sides at foot and head height, and the
//! head-height corners. Blocks are not recovered afterwards.

use super::field::SIDES;
use super::grid::Grid;
use super::view::{Decision, View};
use crate::nav::{feet_cell, Cell};
use crate::world::{BlockPos, Vec3};

/// Blocks to rise with no archers about (a zombie is 1.95 tall: 2 is out of reach, 3 is safe).
pub const RISE_MELEE: i32 = 3;
/// With archers the tower stays low and the box does the protecting.
pub const RISE_ARCHERS: i32 = 2;
/// Blocks of the air box: 4 ledges, 4 foot sides, 4 head sides, 4 head corners.
pub const BOX_BLOCKS: i32 = 16;
/// The roof (a ledge on a side block, then the cell above the head): spiders climb walls, and a
/// roof keeps them out of reach (one outside the wall is 2 blocks away; one on top is above).
pub const ROOF_BLOCKS: i32 = 2;
/// The feet must clear the top of the placed-on block by this much before the place packet.
const CLEAR: f64 = 0.005;

#[derive(Debug, Default, Clone)]
pub struct Pillar {
    /// The feet cell height where the climb began.
    pub base: Option<i32>,
    /// Blocks to rise, and whether the top is wrapped.
    pub rise: i32,
    pub boxed: bool,
    /// The box gets a roof (spiders about).
    pub roof: bool,
    /// The support height at the last height gain, and the rising ticks and separate place
    /// attempts since then (the safety valve: a climb that stalls is given up).
    pub last_top: Option<i32>,
    pub stall: u32,
    pub tries: u32,
    /// The column and support height at the last place attempt, until the next tick shows whether
    /// the block came.
    pub pending: Option<((i32, i32), i32)>,
    /// The column of the climb and the times a knock sideways restarted the count (a bounded few).
    pub col: Option<(i32, i32)>,
    pub restarts: u32,
    /// The climb stalled: the caller drops the plan and keeps the pillar away for a while.
    pub abandoned: bool,
}

/// Rising ticks with no gain of height before the climb is given up.
pub const STALL_TICKS: u32 = 24;
/// The same with nothing close (arrows knock the bot about; only waiting is lost).
pub const STALL_FAR: u32 = 90;
/// Refused place attempts with no gain of height before the climb is given up.
pub const MAX_TRIES: u32 = 3;
/// Sideways knocks that restart the stall count.
pub const MAX_RESTARTS: u32 = 6;
/// Ticks (10 s) the pillar is not chosen again after a stalled climb.
pub const BAN_TICKS: u32 = 200;

/// The cells of the air box around a bot standing in `c`, in an order in which each has a
/// neighbour to be placed against.
pub fn air_box(c: Cell, roof: bool) -> Vec<BlockPos> {
    let mut out = Vec::with_capacity(16);
    for dy in [-1, 0, 1] {
        for (dx, dz) in SIDES {
            out.push(BlockPos::new(c.0 + dx, c.1 + dy, c.2 + dz));
        }
    }
    for (dx, dz) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        out.push(BlockPos::new(c.0 + dx, c.1 + 1, c.2 + dz));
    }
    if roof {
        out.push(BlockPos::new(c.0 + 1, c.1 + 2, c.2));
        out.push(BlockPos::new(c.0, c.1 + 2, c.2));
    }
    out
}

/// The top of the first solid block under the feet column: the height the feet stand on.
pub fn support_top(grid: &dyn Grid, feet: Vec3) -> Option<i32> {
    let c = feet_cell(feet);
    (0..8).map(|d| c.1 - 1 - d).find(|y| grid.kind(BlockPos::new(c.0, *y, c.2)).is_solid()).map(|y| y + 1)
}

/// Leaving the tower or box once the threat is thin: break a side block (head cell first, then
/// the foot cell) on the side with the fewest mobs, then step off to a floor at most 3 blocks
/// down (about 2 health of fall damage).
pub fn descend(v: &View) -> Option<Decision> {
    let c = feet_cell(v.feet);
    let side = SIDES
        .iter()
        .copied()
        .filter(|s| {
            let foot = BlockPos::new(c.0 + s.0, c.1, c.2 + s.1);
            let floor = (1..=3).map(|d| c.1 - d).find(|y| v.grid.kind(BlockPos::new(foot.x, *y, foot.z)).is_solid());
            floor.is_some() && v.grid.kind(BlockPos::new(foot.x, c.1 + 1, foot.z)) != super::grid::Kind::Hazard
        })
        .min_by_key(|s| v.mobs.iter().filter(|m| m.pos.horiz_dist(Vec3::new(f64::from(c.0 + s.0) + 0.5, m.pos.y, f64::from(c.2 + s.1) + 0.5)) < 3.0).count())?;
    let (head, foot) = (BlockPos::new(c.0 + side.0, c.1 + 1, c.2 + side.1), BlockPos::new(c.0 + side.0, c.1, c.2 + side.1));
    for p in [head, foot] {
        if v.grid.kind(p).is_solid() {
            return Some(Decision::Open { at: p });
        }
    }
    let y = (1..=3).map(|d| c.1 - d).find(|y| v.grid.kind(BlockPos::new(foot.x, *y, foot.z)).is_solid())? + 1;
    // on to the floor beyond when there is one (the ledge cell alone is a pocket)
    let far = (foot.x + side.0, foot.z + side.1);
    let beyond = (0..=4).map(|d| c.1 - d).find(|y| super::field::standable(v.grid, (far.0, *y, far.1))).map(|y| (far.0, y, far.1));
    let path = match beyond {
        Some(b) => vec![c, (foot.x, y, foot.z), b],
        None => vec![c, (foot.x, y, foot.z)],
    };
    Some(Decision::Move { path, face: None, sprint: false, why: super::view::Why::Approach })
}

/// Blocks still missing from the box.
pub fn box_missing(grid: &dyn Grid, c: Cell, roof: bool) -> Vec<BlockPos> {
    air_box(c, roof).into_iter().filter(|p| !grid.kind(*p).is_solid()).collect()
}

impl Pillar {
    /// Archers and spiders both call for the low tower and the box: arrows fly over a tall one,
    /// and spiders climb it.
    pub fn new(archers: bool, spiders: bool) -> Pillar {
        let boxed = archers || spiders;
        Pillar { base: None, rise: if boxed { RISE_ARCHERS } else { RISE_MELEE }, boxed, roof: spiders, ..Pillar::default() }
    }

    /// The next tick of the climb or of the box; `None` when there is nothing left to do.
    pub fn step(&mut self, v: &View) -> Option<Decision> {
        let c = feet_cell(v.feet);
        let top = support_top(v.grid, v.feet)?;
        let base = *self.base.get_or_insert(top);
        let height = top - base;
        if self.col.is_some_and(|k| k != (c.0, c.2)) && self.restarts < MAX_RESTARTS {
            // knocked off the tower into another column: a new climb, not a stalled one
            self.restarts += 1;
            (self.last_top, self.stall, self.tries) = (None, 0, 0);
        }
        self.col = Some((c.0, c.2));
        // a place attempt whose block did not show under the feet is a refused one
        if let Some((col, was)) = self.pending.take() {
            if col == (c.0, c.2) && top <= was {
                self.tries += 1;
            }
        }
        if self.last_top.is_none_or(|t| top > t) {
            (self.last_top, self.stall, self.tries) = (Some(top), 0, 0);
        }
        let grounded = v.feet.y - f64::from(top) < 0.01;
        if height < self.rise {
            if v.blocks <= 0 {
                return None;
            }
            if self.stalled(v.mobs.iter().any(|m| !matches!(m.kind(), super::mobs::MobKind::Skeleton | super::mobs::MobKind::Creeper) && v.feet.dist(m.pos) < 3.5)) {
                return None;
            }
            if grounded {
                return Some(Decision::Rise { place: None });
            }
            // knocked off the tower and falling beside it: nothing to place on within reach
            let ready = v.feet.y >= f64::from(top) + 1.0 + CLEAR && v.feet.y < f64::from(top) + 1.6;
            // a mob in the cell (a spider beside the bot) makes the placement impossible: wait
            let cell = BlockPos::new(c.0, top, c.2);
            let place = (ready && super::planb::in_cell(v, cell).is_empty()).then_some(cell);
            if place.is_some() {
                self.pending = Some(((c.0, c.2), top));
            }
            return Some(Decision::Rise { place });
        }
        if !grounded {
            return Some(Decision::Hold { face: Vec3::new(v.feet.x + 1.0, v.feet.y + 1.6, v.feet.z) });
        }
        if self.boxed && v.blocks > 0 {
            if let Some(at) = box_missing(v.grid, c, self.roof).first() {
                return super::planb::place_or_push_n(v, *at, usize::MAX);
            }
        }
        None
    }

    /// Count a rising tick; true (and `abandoned`) when the climb makes no height.
    fn stalled(&mut self, pressed: bool) -> bool {
        self.stall += 1;
        if self.stall > if pressed { STALL_TICKS } else { STALL_FAR } || self.tries >= MAX_TRIES {
            self.abandoned = true;
        }
        self.abandoned
    }

    /// Climbed and (when needed) walled in: nothing more to build.
    pub fn done(&self, v: &View) -> bool {
        let Some(top) = support_top(v.grid, v.feet) else { return false };
        self.base.is_some_and(|b| top - b >= self.rise) && (!self.boxed || box_missing(v.grid, feet_cell(v.feet), self.roof).is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::combat::grid::TestGrid;

    #[test]
    fn the_box_has_eighteen_cells_with_its_roof_and_each_has_a_neighbour_earlier_or_below() {
        let c = (0, 66, 0);
        let b = air_box(c, true);
        assert_eq!(b.len(), (BOX_BLOCKS + ROOF_BLOCKS) as usize);
        assert!(!b.contains(&BlockPos::new(0, 66, 0)) && !b.contains(&BlockPos::new(0, 66, 0)) && b.last() == Some(&BlockPos::new(0, 68, 0)));
        let mut g = TestGrid::flat(64);
        g.fill((0, 64, 0), (0, 65, 0), crate::survival::combat::grid::Kind::Build);
        for (i, p) in b.iter().enumerate() {
            let near = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
            let ok = near.iter().any(|d| {
                let q = BlockPos::new(p.x + d.0, p.y + d.1, p.z + d.2);
                g.kind(q).is_solid() || b[..i].contains(&q)
            });
            assert!(ok, "{p:?} has nothing to be placed against");
        }
    }

    fn stuck_view<'a>(g: &'a TestGrid, mobs: &'a [crate::survival::combat::mobs::Hostile], y: f64) -> View<'a> {
        View { grid: g, feet: Vec3::new(0.5, y, 0.5), mobs, bystanders: &[], projectiles: &[], me: crate::survival::combat::threat::Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 }, since_swing: 0, charge: 13, sweeping: true, has_food: false, blocks: 32, bow: Default::default(), wear: Default::default(), eating: 0 }
    }

    #[test]
    fn a_climb_that_makes_no_height_is_given_up_after_twenty_ticks() {
        let g = TestGrid::flat(64);
        let mut p = Pillar::new(false, false);
        let mut ticks = 0;
        let z = [crate::survival::combat::mobs::Hostile::new(1, 124, Vec3::new(1.5, 64.0, 0.5)).unwrap()];
        while p.step(&stuck_view(&g, &z, 64.0)).is_some() {
            ticks += 1;
            assert!(ticks < 100);
        }
        assert!(p.abandoned && ticks <= STALL_TICKS as usize, "{ticks}");
    }

    #[test]
    fn three_refused_placements_end_the_climb() {
        let g = TestGrid::flat(64);
        let mut p = Pillar::new(false, false);
        let mut n = 0;
        for i in 0..30 {
            // alternate: a tick on the ground, then a tick high enough to place
            let y = if i % 2 == 0 { 64.0 } else { 65.2 };
            if p.step(&stuck_view(&g, &[], y)).is_none() {
                break;
            }
            n += 1;
        }
        assert!(p.abandoned && p.tries >= MAX_TRIES && n < 12, "n={n} {p:?}");
    }
}
