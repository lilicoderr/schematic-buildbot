//! Turning a plan into what the ground walker can do, and when to sprint.

use super::{Blk, Cell, Grid, MoveKind, Plan};

/// On/off switch for using navx in the walker: `MCBOT_NAVX=0` (or `off`/`false`) turns it off.
pub fn flag_from(v: Option<&str>) -> bool {
    !matches!(v, Some("0") | Some("off") | Some("false"))
}

/// Cells of the plan's first moves that the walker can do (walk, diagonal, one up, drop onto solid
/// ground), start included. Stops before water, ladders and anything that places or breaks blocks.
pub fn ground_prefix(g: &dyn Grid, start: Cell, plan: &Plan) -> Vec<Cell> {
    let mut out = vec![start];
    for m in &plan.moves {
        let doable = matches!(m.kind, MoveKind::Walk | MoveKind::Diagonal | MoveKind::Ascend | MoveKind::Fall(_));
        let dry = [m.from, m.to].iter().all(|&c| !matches!(g.at(c), Blk::Water | Blk::Climb));
        if !doable || !dry || m.placed || m.from_placed {
            break;
        }
        out.push(m.to);
    }
    out
}

/// [`ground_prefix`] that also swims: walks and rises through water, and drops into it. Stops
/// before a dive (`SwimDown`: the walker never goes deeper than the plan needs to), a ladder, or
/// anything that places or breaks blocks.
pub fn swim_prefix(g: &dyn Grid, start: Cell, plan: &Plan) -> Vec<Cell> {
    let mut out = vec![start];
    for m in &plan.moves {
        let doable = matches!(
            m.kind,
            MoveKind::Walk
                | MoveKind::Diagonal
                | MoveKind::Ascend
                | MoveKind::Fall(_)
                | MoveKind::SwimUp
        );
        let climbing = [m.from, m.to].iter().any(|&c| g.at(c) == Blk::Climb);
        if !doable || climbing || m.placed || m.from_placed {
            break;
        }
        out.push(m.to);
    }
    out
}

/// Shortest straight level run worth sprinting.
const SPRINT_RUN: usize = 3;

/// Per segment (route[i] -> route[i+1]): sprint it? Only inside a straight, level run of
/// at least `SPRINT_RUN` segments, so turns, jumps and drops are taken at walking pace.
pub fn sprint_flags(route: &[Cell]) -> Vec<bool> {
    let n = route.len().saturating_sub(1);
    let dir = |i: usize| (route[i + 1].0 - route[i].0, route[i + 1].1 - route[i].1, route[i + 1].2 - route[i].2);
    let straight = |i: usize| dir(i).1 == 0;
    let mut flags = vec![false; n];
    let mut i = 0;
    while i < n {
        if !straight(i) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < n && straight(j + 1) && dir(j + 1) == dir(i) {
            j += 1;
        }
        if j + 1 - i >= SPRINT_RUN {
            flags[i..=j].iter_mut().for_each(|f| *f = true);
        }
        i = j + 1;
    }
    flags
}

/// Split a route into chunks of equal sprint state: (first cell index, last cell index, sprint).
pub fn sprint_chunks(route: &[Cell]) -> Vec<(usize, usize, bool)> {
    let flags = sprint_flags(route);
    let mut out: Vec<(usize, usize, bool)> = Vec::new();
    for (i, &f) in flags.iter().enumerate() {
        match out.last_mut() {
            Some(last) if last.2 == f => last.1 = i + 1,
            _ => out.push((i, i + 1, f)),
        }
    }
    out
}

#[cfg(test)]
mod swim_tests {
    use super::*;
    use crate::navx::{plan, Cfg, Goal};

    struct Lake;
    impl Grid for Lake {
        fn at(&self, c: Cell) -> Blk {
            match (c.0, c.1) {
                (_, ..=-2) => Blk::Solid,
                (1..=6, -1..=0) => Blk::Water,
                (_, -1) => Blk::Solid,
                _ => Blk::Air,
            }
        }
    }

    #[test]
    fn a_lake_on_the_way_is_part_of_the_walked_prefix() {
        let g = Lake;
        let p = plan(&g, &Cfg::default(), (0, 0, 0), &Goal::Block((8, 0, 0)));
        assert!(p.complete);
        // the ground prefix stops at the shore; the swimming one goes all the way over
        assert!(ground_prefix(&g, (0, 0, 0), &p).len() < 3);
        assert_eq!(swim_prefix(&g, (0, 0, 0), &p).len(), p.moves.len() + 1);
    }
}
