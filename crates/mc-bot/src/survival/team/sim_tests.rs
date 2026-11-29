//! A deterministic simulation: six bots, a build split into regions, a stone shortage, threats,
//! a night, a call for help and a bot that goes silent. Bots talk to the coordinator only
//! through messages.

use super::coord::Coordinator;
use super::msg::{Msg, Reply};
use super::split::{post_regions, split};
use super::board::{TaskKind, TaskState};
use super::{BotId, Caps, Role, TaskId};
use std::collections::BTreeMap;

struct SimBot {
    id: BotId,
    caps: Caps,
    task: Option<(TaskId, u32)>,
    dead_at: Option<u64>,
}

#[test]
fn six_bots_build_with_threats() {
    let mut co = Coordinator::new(Some((0, 64, 0)));
    let cells: Vec<_> = (0..20).flat_map(|x| (0..4).flat_map(move |y| (0..3).map(move |z| (x, y, z)))).collect();
    let regions = split(&cells, 3);
    let build_ids = post_regions(&mut co.board, &regions, 5);
    for i in 0..8 {
        co.board.post(TaskKind::Gather, Role::Gatherer, 3, (i, 0, 0), "stone");
    }
    co.ledger.set_need("stone", 400);
    let mut bots: Vec<SimBot> = (1..=6)
        .map(|id| SimBot { id, caps: Caps { sword: id >= 5, pickaxe: true, ..Caps::default() }, task: None, dead_at: (id == 3).then_some(500) })
        .collect();
    for b in &bots {
        co.handle(Msg::Hello { bot: b.id, caps: b.caps }, 0);
    }
    let mut working: BTreeMap<TaskId, BotId> = BTreeMap::new();
    let mut done_order: Vec<TaskId> = Vec::new();
    let mut done_by: BTreeMap<BotId, usize> = BTreeMap::new();
    let mut last_roles: BTreeMap<BotId, Role> = BTreeMap::new();
    let (mut changes, mut responded, mut max_guards_in_night) = (0, false, 0);
    let mut finished_at = None;
    for now in 1..3000u64 {
        co.night = (200..300).contains(&(now % 400));
        co.tick(now);
        if (100..140).contains(&now) && now % 10 == 0 {
            co.handle(Msg::Seen { bot: 5, kind: "zombie".into(), pos: (3, 0, 0), threat: 6 }, now);
        }
        if now == 120 {
            let builder = co.alloc.members(Role::Builder)[0];
            co.handle(Msg::Help { bot: builder, pos: (2, 0, 1), severity: 5 }, now);
        }
        if now == 125 {
            let roles: Vec<_> = bots.iter().map(|b| (b.id, co.role(b.id))).collect();
            let who = format!("{roles:?} {:?}", co.help.requests());
            std::fs::write(std::env::temp_dir().join("team_dbg.txt"), &who).ok();
            eprintln!("DBG {who}");
        }
        if now == 140 {
            let b = co.alloc.members(Role::Builder)[0];
            co.handle(Msg::HelpOver { bot: b }, now);
        }
        for b in bots.iter_mut().filter(|b| b.dead_at.is_none_or(|d| now < d)) {
            let r = co.handle(Msg::Beat { bot: b.id, caps: b.caps }, now);
            if matches!(r, Reply::Respond { .. }) {
                responded = true;
            }
            let role = co.role(b.id).expect("every live bot has a role");
            if last_roles.insert(b.id, role).is_some_and(|old| old != role) {
                changes += 1;
            }
            if let Some((id, left)) = b.task {
                if now % 20 == 0 {
                    assert_eq!(co.handle(Msg::Renew { bot: b.id, task: id }, now), Reply::Ok);
                }
                if left > 1 {
                    b.task = Some((id, left - 1));
                    continue;
                }
                if role == Role::Gatherer {
                    co.handle(Msg::Gain { bot: b.id, item: "stone".into(), n: 50 }, now);
                    co.handle(Msg::Drop { bot: b.id, item: "stone".into(), n: 50 }, now);
                }
                assert_eq!(co.handle(Msg::Done { bot: b.id, task: id }, now), Reply::Ok);
                working.remove(&id);
                done_order.push(id);
                *done_by.entry(b.id).or_default() += 1;
                b.task = None;
            } else if let Reply::Task { id, .. } = co.handle(Msg::Claim { bot: b.id }, now) {
                assert!(working.insert(id, b.id).is_none(), "task {id} claimed twice");
                b.task = Some((id, 60));
            }
        }
        // a silent bot's task comes back through the lease; forget its work record then
        working.retain(|t, who| co.board.held_by(*who) == Some(*t));
        if (200..300).contains(&(now % 400)) {
            max_guards_in_night = max_guards_in_night.max(co.alloc.count(Role::Guard));
        }
        if co.board.all_finished() {
            finished_at = Some(now);
            break;
        }
    }
    assert!(finished_at.is_some(), "the team did not finish");
    assert!(co.board.tasks().all(|t| t.state == TaskState::Done), "a task failed for good");
    for (i, id) in build_ids.iter().enumerate() {
        let pos = done_order.iter().position(|d| d == id).unwrap();
        for d in &regions[i].deps {
            assert!(done_order.iter().position(|x| *x == build_ids[*d]).unwrap() < pos, "dependency order");
        }
    }
    assert!(done_by.len() >= 3, "work was shared: {done_by:?}");
    assert!(responded, "a guard answered the call for help");
    assert!(changes <= 10, "roles thrashed: {changes} changes");
    assert!(max_guards_in_night >= 1);
    assert_eq!(co.ledger.stock("stone"), 400);
}

#[test]
fn quiet_team_does_not_change_roles() {
    let mut co = Coordinator::new(None);
    co.ledger.set_need("stone", 500);
    for i in 0..30 {
        co.board.post(TaskKind::Gather, Role::Gatherer, 1, (i, 0, 0), "s");
    }
    co.silent_after = 1 << 40;
    for id in 1..=6 {
        co.handle(Msg::Hello { bot: id, caps: Caps::default() }, 0);
    }
    for now in 1..1000 {
        co.tick(now);
    }
    let before: Vec<_> = (1..=6).map(|i| co.role(i)).collect();
    for now in 1000..3000 {
        co.tick(now);
    }
    let after: Vec<_> = (1..=6).map(|i| co.role(i)).collect();
    assert_eq!(before, after);
}
