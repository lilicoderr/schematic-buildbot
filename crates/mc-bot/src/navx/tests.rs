use super::*;
use std::collections::HashMap;

/// Flat stone floor at y=0 (feet at y=1) with overrides.
struct TestGrid(HashMap<Cell, Blk>);

impl TestGrid {
    fn new() -> Self {
        TestGrid(HashMap::new())
    }
    fn set(&mut self, c: Cell, b: Blk) -> &mut Self {
        self.0.insert(c, b);
        self
    }
    fn wall(&mut self, x: i32, z: i32, ys: std::ops::RangeInclusive<i32>, b: Blk) {
        for y in ys {
            self.0.insert((x, y, z), b);
        }
    }
}

impl Grid for TestGrid {
    fn at(&self, c: Cell) -> Blk {
        self.0.get(&c).copied().unwrap_or(if c.1 <= 0 { Blk::Solid } else { Blk::Air })
    }
}

fn cfg() -> Cfg {
    Cfg::default()
}

#[test]
fn straight_and_diagonal_costs() {
    let g = TestGrid::new();
    let p = plan(&g, &cfg(), (0, 1, 0), &Goal::Block((3, 1, 0)));
    assert!(p.complete);
    assert_eq!(p.cost, 15);
    let d = plan(&g, &cfg(), (0, 1, 0), &Goal::Block((2, 1, 2)));
    assert_eq!(d.cost, 14, "two diagonals");
}

#[test]
fn no_corner_cutting() {
    let mut g = TestGrid::new();
    g.set((1, 1, 0), Blk::Hard).set((1, 2, 0), Blk::Hard);
    let m = moves_from(&g, &cfg(), (0, 1, 0), false);
    assert!(!m.iter().any(|m| m.kind == MoveKind::Diagonal && m.to == (1, 1, 1)));
}

#[test]
fn ascend_one_block() {
    let mut g = TestGrid::new();
    g.set((1, 1, 0), Blk::Solid);
    let p = plan(&g, &cfg(), (0, 1, 0), &Goal::Block((1, 2, 0)));
    assert_eq!(p.moves.len(), 1);
    assert_eq!(p.moves[0].kind, MoveKind::Ascend);
}

#[test]
fn tall_fall_costs_damage_and_water_negates_it() {
    let mut g = TestGrid::new();
    for y in -6..=0 {
        g.set((1, y, 0), Blk::Air);
    }
    g.set((1, -7, 0), Blk::Solid);
    let mut c = cfg();
    c.max_fall = 8;
    let hard = moves_from(&g, &c, (0, 1, 0), false).into_iter().find(|m| matches!(m.kind, MoveKind::Fall(_))).unwrap();
    assert_eq!(hard.kind, MoveKind::Fall(7));
    assert!(hard.cost >= 4 * c.fall_damage_cost);
    g.set((1, -6, 0), Blk::Water);
    let wet = moves_from(&g, &c, (0, 1, 0), false).into_iter().find(|m| matches!(m.kind, MoveKind::Fall(_))).unwrap();
    assert!(wet.cost < hard.cost - 3 * c.fall_damage_cost);
    c.max_fall = 3;
    g.set((1, -6, 0), Blk::Air);
    assert!(!moves_from(&g, &c, (0, 1, 0), false).iter().any(|m| matches!(m.kind, MoveKind::Fall(_))));
}

#[test]
fn lava_is_never_entered_and_costs_nearby() {
    let mut g = TestGrid::new();
    for z in -3..=3 {
        g.set((2, 1, z), Blk::Lava);
    }
    g.set((2, 0, 0), Blk::Solid);
    let p = plan(&g, &cfg(), (0, 1, 0), &Goal::Block((4, 1, 0)));
    assert!(!p.moves.iter().any(|m| g.at(m.to) == Blk::Lava));
    let n = nearby_walk_cost(&g, (1, 1, 0));
    assert!(n >= 5 + cfg().lava_near_cost);
}

fn nearby_walk_cost(g: &TestGrid, to: Cell) -> u32 {
    moves_from(g, &cfg(), (0, 1, 0), false).into_iter().find(|m| m.to == to).unwrap().cost
}

#[test]
fn ladder_climb_and_swim() {
    let mut g = TestGrid::new();
    g.wall(1, 0, 1..=4, Blk::Solid);
    g.wall(0, 0, 1..=4, Blk::Climb);
    let p = plan(&g, &cfg(), (0, 1, 0), &Goal::Y(4));
    assert!(p.complete);
    assert!(p.moves.iter().all(|m| m.kind == MoveKind::ClimbUp));
    let mut w = TestGrid::new();
    w.wall(0, 0, -2..=2, Blk::Water);
    let s = plan(&w, &cfg(), (0, -2, 0), &Goal::Y(2));
    assert!(s.complete && s.moves.iter().all(|m| m.kind == MoveKind::SwimUp));
}

#[test]
fn goal_types() {
    let g = TestGrid::new();
    let s = (0, 1, 0);
    let near = plan(&g, &cfg(), s, &Goal::Near((10, 1, 0), 3));
    assert_eq!(near.end(s), (7, 1, 0));
    let xz = plan(&g, &cfg(), s, &Goal::Xz(0, 4));
    assert_eq!(xz.end(s), (0, 1, 4));
    let any = plan(&g, &cfg(), s, &Goal::Any(vec![Goal::Block((9, 1, 9)), Goal::Block((0, 1, 2))]));
    assert_eq!(any.end(s), (0, 1, 2));
    assert!(Goal::Y(5).reached((9, 5, 9)) && !Goal::Y(5).reached((9, 4, 9)));
}

#[test]
fn pillar_up_needs_place_permission() {
    let g = TestGrid::new();
    let s = (0, 1, 0);
    let mut tight = cfg();
    tight.max_nodes = 300;
    assert!(!plan(&g, &tight, s, &Goal::Y(4)).complete);
    let mut c = cfg();
    c.can_place = true;
    let p = plan(&g, &c, s, &Goal::Y(4));
    assert!(p.complete);
    assert_eq!(p.moves.len(), 3);
    assert!(p.moves.iter().all(|m| m.kind == MoveKind::Pillar));
}

#[test]
fn bridge_over_gap() {
    let mut g = TestGrid::new();
    for x in 1..=3 {
        g.set((x, 0, 0), Blk::Air).set((x, -1, 0), Blk::Air);
        for z in (-30..=30).filter(|&z| z != 0) {
            g.wall(x, z, 0..=3, Blk::Hard);
        }
    }
    g.set((4, 0, 0), Blk::Solid);
    let goal = Goal::Block((4, 1, 0));
    let mut tight = cfg();
    tight.max_nodes = 300;
    assert!(!plan(&g, &tight, (0, 1, 0), &goal).complete);
    let mut c = cfg();
    c.can_place = true;
    c.max_fall = 0;
    let p = plan(&g, &c, (0, 1, 0), &goal);
    assert!(p.complete);
    assert_eq!(p.moves.iter().filter(|m| m.kind == MoveKind::Bridge).count(), 3);
}

#[test]
fn tunnel_through_wall_costs_breaks_and_refuses_lava_side() {
    let mut g = TestGrid::new();
    for z in -30..=30 {
        g.wall(2, z, 1..=3, Blk::Solid);
    }
    let goal = Goal::Block((4, 1, 0));
    let mut tight = cfg();
    tight.max_nodes = 300;
    assert!(!plan(&g, &tight, (0, 1, 0), &goal).complete);
    let mut c = cfg();
    c.can_break = true;
    let p = plan(&g, &c, (0, 1, 0), &goal);
    assert!(p.complete);
    assert_eq!(p.moves.iter().filter(|m| matches!(m.kind, MoveKind::Tunnel { breaks: 2 })).count(), 1);
    g.set((2, 1, 1), Blk::Lava);
    let q = plan(&g, &c, (0, 1, 0), &goal);
    assert!(!q.moves.iter().any(|m| m.to == (2, 1, 0) && matches!(m.kind, MoveKind::Tunnel { .. })));
}

#[test]
fn dig_down_to_goal_level() {
    let g = TestGrid::new();
    let mut c = cfg();
    c.can_break = true;
    let p = plan(&g, &c, (0, 1, 0), &Goal::Y(-2));
    assert!(p.complete);
    assert_eq!(p.moves.len(), 3);
}

#[test]
fn budget_gives_partial_path_toward_goal() {
    let g = TestGrid::new();
    let mut c = cfg();
    c.max_nodes = 40;
    let s = (0, 1, 0);
    let p = plan(&g, &c, s, &Goal::Block((200, 1, 0)));
    assert!(!p.complete);
    assert!(p.end(s).0 > 5, "partial path heads for the goal, ends at {:?}", p.end(s));
}

#[test]
fn navigator_replans_when_block_placed_on_path() {
    let mut g = TestGrid::new();
    let mut nav = Navigator::new(Goal::Block((6, 1, 0)), cfg());
    let m = nav.next(&g, (0, 1, 0), &[]).unwrap();
    assert_eq!(nav.replans, 1);
    let at = m.to;
    assert!(nav.next(&g, at, &[]).is_some());
    assert_eq!(nav.replans, 1, "no change, no replan");
    g.wall(3, 0, 1..=2, Blk::Hard);
    g.wall(3, 1, 1..=2, Blk::Hard);
    g.wall(3, -1, 1..=2, Blk::Hard);
    let at2 = (2, 1, 0);
    let n = nav.next(&g, at2, &[(3, 1, 0), (3, 2, 0)]).unwrap();
    assert_eq!(nav.replans, 2);
    assert_ne!(n.to, (3, 1, 0));
}

#[test]
fn navigator_notices_illegal_move_without_change_list() {
    let mut g = TestGrid::new();
    let mut nav = Navigator::new(Goal::Block((6, 1, 0)), cfg());
    nav.next(&g, (0, 1, 0), &[]).unwrap();
    g.set((2, 0, 0), Blk::Lava);
    g.set((2, 1, 0), Blk::Lava);
    nav.next(&g, (1, 1, 0), &[]).unwrap();
    assert_eq!(nav.replans, 2);
}

#[test]
fn plan_with_a_closure_goal_finds_nearest_matching_cell() {
    let g = TestGrid::new();
    let s = (0, 1, 0);
    let p = plan_with(&g, &cfg(), s, &|c| c.0 >= 3 && c.2 >= 1, &|_| 0);
    assert!(p.complete);
    assert_eq!(p.end(s).0, 3);
}

#[test]
fn ground_prefix_stops_before_moves_the_walker_cannot_do() {
    let mut g = TestGrid::new();
    for z in -30..=30 {
        g.wall(2, z, 1..=3, Blk::Solid);
    }
    let mut c = cfg();
    c.can_break = true;
    let s = (0, 1, 0);
    let p = plan(&g, &c, s, &Goal::Block((4, 1, 0)));
    assert!(p.complete);
    let cells = ground_prefix(&g, s, &p);
    assert_eq!(cells, vec![(0, 1, 0), (1, 1, 0)], "walks up to the wall, tunnelling is not done by the walker");
    let wet = {
        let mut w = TestGrid::new();
        w.set((1, 1, 0), Blk::Water).set((1, 0, 0), Blk::Solid);
        w
    };
    let q = plan(&wet, &cfg(), s, &Goal::Block((3, 1, 0)));
    assert!(ground_prefix(&wet, s, &q).iter().all(|&c| wet.at(c) != Blk::Water));
}

#[test]
fn sprint_only_on_long_straight_level_runs() {
    let route: Vec<Cell> = (0..8).map(|x| (x, 1, 0)).collect();
    let f = sprint_flags(&route);
    assert_eq!(f.len(), route.len() - 1);
    assert!(f[0] && f[3]);
    let turn = vec![(0, 1, 0), (1, 1, 0), (1, 1, 1), (2, 1, 1)];
    assert!(sprint_flags(&turn).iter().all(|&s| !s), "short zig-zag walks");
    let up = vec![(0, 1, 0), (1, 1, 0), (2, 1, 0), (3, 1, 0), (4, 2, 0)];
    let u = sprint_flags(&up);
    assert!(u[0] && !u[3], "no sprint on the segment that jumps up or drops");
    assert_eq!(sprint_chunks(&route), vec![(0, 7, true)]);
}

#[test]
fn flag_parsing() {
    assert!(flag_from(None));
    assert!(flag_from(Some("1")));
    assert!(!flag_from(Some("0")));
    assert!(!flag_from(Some("off")));
}

#[test]
fn far_goal_makes_progress_segment_by_segment() {
    let g = TestGrid::new();
    let mut c = cfg();
    c.max_nodes = 40;
    let s = (0, 1, 0);
    let goal = Goal::Block((200, 1, 0));
    let mut at = s;
    for _ in 0..60 {
        let p = plan(&g, &c, at, &goal);
        let r = ground_prefix(&g, at, &p);
        assert!(r.len() > 1, "every segment moves");
        at = *r.last().unwrap();
        if goal.reached(at) {
            break;
        }
    }
    assert_eq!(at, (200, 1, 0));
}
