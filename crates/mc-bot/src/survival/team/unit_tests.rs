use super::alloc::{targets, Allocator, Demand};
use super::board::{TaskBoard, TaskKind, TaskState};
use super::coop::{assign_guards, GuardOrder, HelpDesk};
use super::danger::{DangerBoard, Sighting};
use super::ledger::Ledger;
use super::msg::{Msg, Reply};
use super::split::{post_regions, split};
use super::transport::{ask, channel_pair, serve, LineTransport, Transport};
use super::coord::Coordinator;
use super::view::Threat;
use super::{Caps, Role};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

fn caps() -> Caps {
    Caps::default()
}

#[test]
fn claim_lease_expiry_and_retry() {
    let mut b = TaskBoard::new();
    let t = b.post(TaskKind::Gather, Role::Gatherer, 5, (0, 0, 0), "stone");
    assert_eq!(b.claim(1, Role::Gatherer, &caps(), 0, 10), Some(t));
    assert_eq!(b.claim(2, Role::Gatherer, &caps(), 1, 10), None, "no double claim");
    assert_eq!(b.expire(9), Vec::<u32>::new());
    assert_eq!(b.expire(10), vec![t]);
    assert_eq!(b.claim(1, Role::Gatherer, &caps(), 11, 10), None, "the failing bot waits for another");
    assert_eq!(b.claim(2, Role::Gatherer, &caps(), 11, 10), Some(t));
    assert!(!b.complete(1, t));
    assert!(b.complete(2, t));
}

#[test]
fn failing_three_times_ends_the_task() {
    let mut b = TaskBoard::new();
    let t = b.post(TaskKind::Farm, Role::Farmer, 1, (0, 0, 0), "wheat");
    for bot in [1, 2, 1] {
        assert_eq!(b.claim(bot, Role::Farmer, &caps(), 0, 5), Some(t));
        assert!(b.fail(bot, t));
    }
    assert_eq!(b.get(t).map(|t| t.state.clone()), Some(TaskState::Failed));
}

#[test]
fn priority_then_distance_and_dependencies() {
    let mut b = TaskBoard::new();
    let far = b.post(TaskKind::Gather, Role::Gatherer, 9, (50, 0, 0), "far");
    let near = b.post(TaskKind::Gather, Role::Gatherer, 1, (1, 0, 0), "near");
    let dep = b.post(TaskKind::Gather, Role::Gatherer, 9, (0, 0, 0), "dep");
    b.get_mut(dep).unwrap().deps = vec![far];
    assert_eq!(b.claim(1, Role::Gatherer, &caps(), 0, 5), Some(far));
    assert_eq!(b.claim(2, Role::Gatherer, &caps(), 0, 5), Some(near), "dep not ready");
    assert!(b.complete(1, far));
    assert_eq!(b.claim(1, Role::Gatherer, &caps(), 0, 5), Some(dep));
}

#[test]
fn ledger_moves_are_checked() {
    let mut l = Ledger::new(Some((0, 64, 0)));
    l.set_need("stone", 400);
    assert_eq!(l.deficits(), vec![("stone".to_string(), 400)]);
    l.gain(1, "stone", 64);
    assert!(l.deposit(1, "stone", 100).is_err());
    assert!(l.deposit(1, "stone", 64).is_ok());
    assert!(l.withdraw(2, "stone", 65).is_err());
    assert_eq!(l.total_deficit(), 336);
    assert!(l.withdraw(2, "stone", 30).is_ok());
    assert_eq!((l.stock("stone"), l.carried_by(2, "stone")), (34, 30));
    assert_eq!(l.total_deficit(), 336, "carried stone still counts");
}

#[test]
fn danger_merges_and_expires() {
    let mut d = DangerBoard::new(100);
    let s = |p, t| Sighting { kind: "zombie".into(), pos: p, tick: t, by: 1, threat: 3 };
    d.report(s((0, 0, 0), 0));
    d.report(s((1, 0, 0), 5));
    assert_eq!(d.all().len(), 1);
    d.report(s((40, 0, 0), 0));
    assert_eq!(d.level(), 6);
    d.prune(103);
    assert_eq!(d.all().len(), 1);
}

#[test]
fn targets_follow_demand() {
    let calm = Demand { build_work: 10, ..Default::default() };
    assert_eq!(targets(6, &calm).values().sum::<usize>(), 6);
    let need = Demand { build_work: 10, deficit: 400, ..Default::default() };
    assert!(targets(6, &need)[&Role::Gatherer] >= 2);
    let night = Demand { build_work: 10, night: true, danger: 10, ..Default::default() };
    assert!(targets(6, &night)[&Role::Guard] >= 2);
    assert!(targets(2, &night)[&Role::Builder] >= 1);
}

#[test]
fn rebalance_respects_hold_time() {
    let bots: BTreeMap<u32, Caps> = (1..=6).map(|i| (i, Caps { sword: true, ..caps() })).collect();
    let mut a = Allocator::new(100, 1);
    let calm = Demand { build_work: 10, deficit: 50, ..Default::default() };
    a.rebalance(0, &bots, &calm);
    let before = a.count(Role::Guard);
    let hot = Demand { build_work: 10, deficit: 50, danger: 7, night: true, ..Default::default() };
    assert!(a.rebalance(10, &bots, &hot).is_empty(), "too early");
    assert!(!a.rebalance(100, &bots, &hot).is_empty());
    assert!(a.count(Role::Guard) > before);
}

#[test]
fn region_split_covers_each_block_once_in_order() {
    let cells: Vec<_> = (0..12).flat_map(|x| (0..5).flat_map(move |y| (0..3).map(move |z| (x, y, z)))).collect();
    let rs = split(&cells, 3);
    let mut seen = BTreeSet::new();
    for r in &rs {
        for c in &r.cells {
            assert!(seen.insert(*c), "{c:?} in two regions");
        }
    }
    assert_eq!(seen.len(), cells.len());
    for (i, r) in rs.iter().enumerate() {
        assert!(r.deps.iter().all(|d| *d < i && rs[*d].y < r.y));
    }
    assert!(rs.iter().filter(|r| r.y == 0).count() == 3);
    let mut b = TaskBoard::new();
    let ids = post_regions(&mut b, &rs, 5);
    assert_eq!(ids.len(), rs.len());
    let first = b.claim(1, Role::Builder, &caps(), 0, 9).unwrap();
    assert!(rs[(first - 1) as usize].deps.is_empty(), "layer 0 first");
}

#[test]
fn guards_cover_builders_and_threats() {
    let mut d = DangerBoard::new(100);
    d.report(Sighting { kind: "creeper".into(), pos: (10, 0, 0), tick: 0, by: 1, threat: 5 });
    let o = assign_guards(&[(7, (12, 0, 0)), (8, (0, 0, 30)), (9, (0, 0, 31))], &[(1, (0, 0, 0)), (2, (0, 0, 20))], &d);
    assert_eq!(o[&7], GuardOrder::Intercept((10, 0, 0)));
    assert_ne!(o[&8], o[&9], "the two builders are covered by one guard each");
    let none = assign_guards(&[(7, (0, 0, 0))], &[], &d);
    assert_eq!(none[&7], GuardOrder::Patrol);
}

#[test]
fn nearest_guard_answers_help_once() {
    let mut h = HelpDesk::new(50);
    let guards = [(7, (100, 0, 0)), (8, (5, 0, 0))];
    h.request(1, (0, 0, 0), 3, 0);
    h.request(1, (1, 0, 0), 4, 1);
    assert_eq!(h.requests().len(), 1);
    assert_eq!(h.dispatch(&guards), vec![(8, 1, (1, 0, 0))]);
    assert!(h.dispatch(&guards).is_empty(), "already answered");
    h.request(2, (90, 0, 0), 2, 2);
    assert_eq!(h.dispatch(&guards), vec![(7, 2, (90, 0, 0))], "a busy guard is not sent twice");
    assert!(h.resolve(1));
    h.expire(60);
    assert!(h.requests().is_empty());
}

#[test]
fn codec_round_trips() {
    let c = Caps { pos: (1, -2, 3), health: 15.5, food: 18, armor: 4, sword: true, bow: false, pickaxe: true, axe: false, hoe: true };
    let msgs = vec![
        Msg::Hello { bot: 1, caps: c },
        Msg::Beat { bot: 2, caps: c },
        Msg::Claim { bot: 3 },
        Msg::Seen { bot: 1, kind: "zombie".into(), pos: (5, 6, -7), threat: 4 },
        Msg::Help { bot: 1, pos: (0, 0, 0), severity: 9 },
        Msg::Drop { bot: 1, item: "stone".into(), n: 64 },
        Msg::Bye { bot: 9 },
        Msg::Query { bot: 2, pos: (1, 2, 3), r: 30 },
    ];
    for m in msgs {
        assert_eq!(Msg::decode(&m.encode()), Some(m));
    }
    for r in [Reply::Role { role: Role::Guard, shelter: true }, Reply::Task { id: 4, pos: (1, 2, 3) }, Reply::Order(GuardOrder::Escort(2)), Reply::Denied("not the holder".into()), Reply::NoTask, Reply::Threats(vec![]), Reply::Threats(vec![Threat { kind: "zombie".into(), pos: (1, 2, 3), threat: 4 }])] {
        assert_eq!(Reply::decode(&r.encode()), Some(r));
    }
    assert_eq!(Msg::decode("CLAIM x"), None);
    assert_eq!(Msg::decode("NOPE 1"), None);
}

#[test]
fn channel_and_line_transports_serve() {
    let mut co = Coordinator::new(None);
    let (mut bot, mut srv) = channel_pair();
    bot.send_line(&Msg::Hello { bot: 1, caps: caps() }.encode()).unwrap();
    bot.send_line("garbage").unwrap();
    assert_eq!(serve(&mut co, &mut srv, 0).unwrap(), 2);
    assert!(matches!(Reply::decode(&bot.recv_line().unwrap().unwrap()), Some(Reply::Role { .. })));
    assert_eq!(Reply::decode(&bot.recv_line().unwrap().unwrap()), Some(Reply::Denied("bad message".into())));
    let input = Cursor::new(format!("{}\n", Msg::Claim { bot: 5 }.encode()).into_bytes());
    let mut line = LineTransport { reader: input, writer: Vec::new() };
    assert_eq!(serve(&mut co, &mut line, 1).unwrap(), 1);
    assert_eq!(String::from_utf8(line.writer).unwrap().trim(), "DENIED unknown bot");
    let (mut a, _b) = channel_pair();
    assert_eq!(ask(&mut a, &Msg::Claim { bot: 1 }).unwrap(), None);
}

#[test]
fn no_demand_means_no_guards_and_no_moves() {
    let idle = Demand::default();
    let t = targets(6, &idle);
    assert_eq!(t[&Role::Guard], 0);
    assert_eq!(t.values().sum::<usize>(), 6);
    let bots: BTreeMap<u32, Caps> = (1..=6).map(|i| (i, caps())).collect();
    let mut a = Allocator::new(0, 3);
    let busy = Demand { build_work: 5, mine_deficit: 100, ..Default::default() };
    a.rebalance(0, &bots, &busy);
    let roles: Vec<_> = (1..=6).map(|i| a.role(i)).collect();
    assert!(a.rebalance(1, &bots, &idle).is_empty(), "idle keeps the current roles");
    assert_eq!(roles, (1..=6).map(|i| a.role(i)).collect::<Vec<_>>());
}

#[test]
fn miners_get_ore_work_and_gatherers_the_rest() {
    let mine = Demand { mine_deficit: 300, ..Default::default() };
    let t = targets(5, &mine);
    assert!(t[&Role::Miner] >= 3 && t[&Role::Gatherer] == 0);
    let wood = Demand { deficit: 300, ..Default::default() };
    assert!(targets(5, &wood)[&Role::Gatherer] >= 3);
    let mut l = Ledger::new(None);
    l.set_need("cobblestone", 100);
    l.set_need("oak_log", 20);
    l.set_need("iron_ore", 5);
    assert_eq!(l.mining_deficit(), 105);
    assert_eq!(l.total_deficit() - l.mining_deficit(), 20);
    let pick = Caps { pickaxe: true, ..caps() };
    assert!(pick.score(Role::Miner) > caps().score(Role::Miner));
    assert_eq!(Role::parse("miner"), Some(Role::Miner));
}
