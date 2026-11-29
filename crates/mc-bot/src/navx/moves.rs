use super::{Blk, Cell, Cfg, Grid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    Walk,
    Diagonal,
    Ascend,
    Fall(i32),
    ClimbUp,
    ClimbDown,
    SwimUp,
    SwimDown,
    /// Break what blocks the way, then walk (or step up).
    Tunnel { breaks: u8 },
    /// Break the floor and drop one.
    DigDown,
    Bridge,
    Pillar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub kind: MoveKind,
    pub from: Cell,
    pub to: Cell,
    pub cost: u32,
    /// `from` stands on a block this path placed (the grid does not know it yet).
    pub from_placed: bool,
    /// `to` stands on a block this move places.
    pub placed: bool,
}

const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn add(c: Cell, dx: i32, dy: i32, dz: i32) -> Cell {
    (c.0 + dx, c.1 + dy, c.2 + dz)
}

/// Can the body (feet + head) occupy `c` as is?
fn open(g: &dyn Grid, c: Cell) -> bool {
    g.at(c).passable() && g.at(add(c, 0, 1, 0)).passable()
}

/// Something under `c` carries the player, or the cell is water/ladder.
pub fn stand(g: &dyn Grid, c: Cell) -> bool {
    let here = g.at(c);
    here == Blk::Water || here == Blk::Climb || g.at(add(c, 0, -1, 0)).full()
}

/// Extra cost for being next to lava or a hazard.
fn nearby(g: &dyn Grid, cfg: &Cfg, c: Cell) -> u32 {
    let mut cost = 0;
    for (dx, dz) in DIRS {
        for dy in [-1, 0, 1] {
            match g.at(add(c, dx, dy, dz)) {
                Blk::Lava => cost = cost.max(cfg.lava_near_cost),
                Blk::Hazard => cost = cost.max(cfg.hazard_near_cost),
                _ => {}
            }
        }
    }
    cost + if g.at(add(c, 0, 2, 0)) == Blk::Lava { cfg.lava_near_cost } else { 0 }
}

/// Breaking `c` must not let lava flow in.
fn safe_break(g: &dyn Grid, c: Cell) -> bool {
    let b = g.at(c);
    b == Blk::Solid && ![(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, 0, 1), (0, 0, -1)].iter().any(|&(x, y, z)| g.at(add(c, x, y, z)) == Blk::Lava)
}

fn step_cost(g: &dyn Grid, cfg: &Cfg, to: Cell, base: u32) -> u32 {
    base + nearby(g, cfg, to) + if g.at(to) == Blk::Water { 7 } else { 0 }
}

/// Every legal move from feet cell `c`.
pub fn moves_from(g: &dyn Grid, cfg: &Cfg, c: Cell, from_placed: bool) -> Vec<Move> {
    let mut out = Vec::new();
    let mut push = |kind, to: Cell, cost: u32| {
        let placed = matches!(kind, MoveKind::Bridge | MoveKind::Pillar);
        out.push(Move { kind, from: c, to, cost, from_placed, placed })
    };
    let grounded = from_placed || stand(g, c);
    let below = g.at(add(c, 0, -1, 0));
    for (dx, dz) in DIRS {
        let n = add(c, dx, 0, dz);
        if grounded && open(g, n) && stand(g, n) {
            push(MoveKind::Walk, n, step_cost(g, cfg, n, 5));
        }
        let up = add(n, 0, 1, 0);
        if grounded && g.at(add(c, 0, 2, 0)).passable() && open(g, up) && stand(g, up) && g.at(n).full() {
            push(MoveKind::Ascend, up, step_cost(g, cfg, up, 9));
        }
        if grounded && open(g, n) && !stand(g, n) {
            for d in 1..=cfg.max_fall {
                let l = add(n, 0, -d, 0);
                if !g.at(l).passable() {
                    break;
                }
                if stand(g, l) {
                    let wet = g.at(l) == Blk::Water;
                    let dmg = if wet || d <= 3 { 0 } else { (d - 3) as u32 * cfg.fall_damage_cost };
                    push(MoveKind::Fall(d), l, step_cost(g, cfg, l, 6 + 2 * d as u32 + dmg));
                    break;
                }
            }
        }
        tunnel(g, cfg, c, (dx, dz), grounded, &mut push);
        if cfg.can_place && grounded && (from_placed || below.full()) && open(g, n) && g.at(add(n, 0, -1, 0)) == Blk::Air {
            push(MoveKind::Bridge, n, step_cost(g, cfg, n, 5 + cfg.place_cost));
        }
    }
    if grounded {
        diagonals(g, cfg, c, &mut push);
    }
    vertical(g, cfg, c, grounded, &mut push);
    out
}

fn diagonals(g: &dyn Grid, cfg: &Cfg, c: Cell, push: &mut dyn FnMut(MoveKind, Cell, u32)) {
    for (dx, dz) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        let n = add(c, dx, 0, dz);
        if open(g, add(c, dx, 0, 0)) && open(g, add(c, 0, 0, dz)) && open(g, n) && stand(g, n) {
            push(MoveKind::Diagonal, n, step_cost(g, cfg, n, 7));
        }
    }
}

fn vertical(g: &dyn Grid, cfg: &Cfg, c: Cell, grounded: bool, push: &mut dyn FnMut(MoveKind, Cell, u32)) {
    let here = g.at(c);
    let (up, dn) = (add(c, 0, 1, 0), add(c, 0, -1, 0));
    if here == Blk::Climb && g.at(add(c, 0, 2, 0)).passable() && g.at(up).passable() {
        push(MoveKind::ClimbUp, up, step_cost(g, cfg, up, 8));
    }
    if (here == Blk::Climb || g.at(dn) == Blk::Climb) && g.at(dn).passable() {
        push(MoveKind::ClimbDown, dn, step_cost(g, cfg, dn, 5));
    }
    if here == Blk::Water && g.at(up).passable() && g.at(add(c, 0, 2, 0)).passable() {
        push(MoveKind::SwimUp, up, step_cost(g, cfg, up, 10));
    }
    if here == Blk::Water && g.at(dn) == Blk::Water {
        push(MoveKind::SwimDown, dn, step_cost(g, cfg, dn, 8));
    }
    if cfg.can_place && grounded && here == Blk::Air && g.at(up).passable() && g.at(add(c, 0, 2, 0)).passable() {
        push(MoveKind::Pillar, up, step_cost(g, cfg, up, 2 + cfg.place_cost));
    }
    if cfg.can_break && grounded && safe_break(g, dn) && g.at(add(dn, 0, -1, 0)).full() && !nearby_lava(g, dn) {
        push(MoveKind::DigDown, dn, step_cost(g, cfg, dn, 6 + cfg.break_cost));
    }
}

fn nearby_lava(g: &dyn Grid, c: Cell) -> bool {
    DIRS.iter().any(|&(dx, dz)| g.at(add(c, dx, 0, dz)) == Blk::Lava)
}

fn tunnel(g: &dyn Grid, cfg: &Cfg, c: Cell, d: (i32, i32), grounded: bool, push: &mut dyn FnMut(MoveKind, Cell, u32)) {
    if !cfg.can_break || !grounded {
        return;
    }
    let n = add(c, d.0, 0, d.1);
    let cells = [n, add(n, 0, 1, 0)];
    let solid: Vec<Cell> = cells.iter().copied().filter(|&x| g.at(x) == Blk::Solid).collect();
    let ok = cells.iter().all(|&x| g.at(x).passable() || safe_break(g, x));
    if ok && !solid.is_empty() && stand(g, n) {
        let b = solid.len() as u32;
        push(MoveKind::Tunnel { breaks: b as u8 }, n, step_cost(g, cfg, n, 5 + b * cfg.break_cost));
    }
}
