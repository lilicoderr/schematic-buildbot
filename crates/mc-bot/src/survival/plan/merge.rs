//! Batches equal tasks together where the dependencies allow it, then orders the graph.

use super::graph::{Action, Dimension, Task, TaskId};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// Everything about an action except its amounts.
fn key(action: &Action) -> String {
    match action {
        Action::Gather { item, blocks, tool, dimension, .. } => format!("g {item} {blocks:?} {tool:?} {dimension:?}"),
        Action::Craft { item, per_craft, inputs, pattern, .. } => format!("c {item} {per_craft} {inputs:?} {pattern:?}"),
        Action::Smelt { item, input, fuel, .. } => format!("s {item} {input} {fuel}"),
        Action::Hunt { item, mobs, hostile, .. } => format!("u {item} {mobs:?} {hostile}"),
        Action::Smith { item, .. } => format!("m {item}"),
        Action::Manual { item, reason, hint, .. } => format!("h {item} {reason:?} {hint}"),
    }
}

fn add(into: &mut Action, from: &Action) {
    match (into, from) {
        (Action::Gather { count, breaks, dig_ticks, .. }, Action::Gather { count: c, breaks: b, dig_ticks: d, .. }) => {
            *count += c;
            *breaks += b;
            *dig_ticks += d;
        }
        (Action::Hunt { count, kills, seconds, .. }, Action::Hunt { count: c, kills: k, seconds: s, .. }) => {
            *count += c;
            *kills += k;
            *seconds += s;
        }
        (Action::Craft { times, .. }, Action::Craft { times: t, .. }) => *times += t,
        (Action::Smelt { count, fuel, fuel_count, .. }, Action::Smelt { count: c, .. }) => {
            *count += c;
            // one batch rounds the fuel up once, not once per item
            let burn = u64::from(super::data::Data::get().fuels.get(fuel.as_str()).copied().unwrap_or(1).max(1));
            *fuel_count = (u64::from(*count) * 200).div_ceil(burn) as u32;
        }
        (Action::Smith { count, .. }, Action::Smith { count: c, .. }) => *count += c,
        (Action::Manual { count, inputs, .. }, Action::Manual { count: c, inputs: more, .. }) => {
            *count += c;
            for (have, (_, n)) in inputs.iter_mut().zip(more) {
                have.1 += n;
            }
        }
        _ => {}
    }
}

/// Does `from` need `on`, directly or through other tasks?
fn needs(deps: &[BTreeSet<TaskId>], from: TaskId, on: TaskId) -> bool {
    let mut seen = BTreeSet::new();
    let mut todo = vec![from];
    while let Some(t) = todo.pop() {
        for &d in &deps[t] {
            if d == on {
                return true;
            }
            if seen.insert(d) {
                todo.push(d);
            }
        }
    }
    false
}

pub fn merge(tasks: Vec<Task>) -> Vec<Task> {
    let mut deps: Vec<BTreeSet<TaskId>> = tasks.iter().map(|t| t.deps.iter().copied().collect()).collect();
    let mut actions: Vec<Option<Action>> = tasks.into_iter().map(|t| Some(t.action)).collect();
    let mut groups: BTreeMap<String, Vec<TaskId>> = BTreeMap::new();
    for j in 0..actions.len() {
        let Some(action) = actions[j].clone() else { continue };
        let group = groups.entry(key(&action)).or_default();
        let Some(&i) = group.iter().find(|&&i| !needs(&deps, j, i) && !needs(&deps, i, j)) else {
            group.push(j);
            continue;
        };
        if let Some(into) = actions[i].as_mut() {
            add(into, &action);
        }
        actions[j] = None;
        let moved = std::mem::take(&mut deps[j]);
        deps[i].extend(moved);
        for d in deps.iter_mut() {
            if d.remove(&j) {
                d.insert(i);
            }
        }
    }
    order(actions, deps)
}

/// A valid order that keeps the solver's order where it can and leaves other dimensions late.
fn order(mut actions: Vec<Option<Action>>, deps: Vec<BTreeSet<TaskId>>) -> Vec<Task> {
    let rank = |a: &Action| match a {
        Action::Gather { dimension, .. } => *dimension,
        _ => Dimension::Overworld,
    };
    let mut waiting: Vec<usize> = deps.iter().map(BTreeSet::len).collect();
    let mut users: Vec<Vec<TaskId>> = vec![Vec::new(); actions.len()];
    for (t, d) in deps.iter().enumerate() {
        for &on in d {
            users[on].push(t);
        }
    }
    let mut ready = BinaryHeap::new();
    for (t, a) in actions.iter().enumerate() {
        if let Some(a) = a.as_ref().filter(|_| waiting[t] == 0) {
            ready.push(Reverse((rank(a), t)));
        }
    }
    let mut renamed = vec![usize::MAX; actions.len()];
    let mut out: Vec<Task> = Vec::new();
    while let Some(Reverse((_, t))) = ready.pop() {
        let Some(action) = actions[t].take() else { continue };
        renamed[t] = out.len();
        let mut new_deps: Vec<TaskId> = deps[t].iter().map(|&d| renamed[d]).collect();
        new_deps.sort_unstable();
        out.push(Task { id: out.len(), action, deps: new_deps });
        for &u in &users[t] {
            waiting[u] -= 1;
            if let Some(a) = actions[u].as_ref().filter(|_| waiting[u] == 0) {
                ready.push(Reverse((rank(a), u)));
            }
        }
    }
    out
}
