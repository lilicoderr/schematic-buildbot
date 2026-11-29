//! The thread of one bot of a cooperative run.

use super::{overdue, Shared, STALL_LIMIT};
use crate::multi::gate::Gate;
use crate::multi::{files, site};
use crate::builder::PlayClient;
use crate::exec::{self, Opts};
use crate::exec_repair::{self, Offset};
use crate::extras::Extras;
use crate::multi::Part;
use crate::nav::{feet_cell, Terrain};
use crate::run_state;
use crate::scaffold::Site;
use crate::sim::World;
use crate::site_check;
use crate::tr;
use crate::world::BlockPos;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file(sh: &Shared, k: usize, bot: usize, ext: &str) -> PathBuf {
    site::part_file(&sh.cfg.state_dir, k, bot, ext)
}

/// The part of `bot` in phase `k`.
fn part<'a>(sh: &'a Shared, k: usize, bot: usize) -> Option<&'a Part> {
    sh.multi.phases.get(k)?.iter().find(|p| p.bot == bot)
}

fn saved(sh: &Shared, k: usize, bot: usize) -> Option<run_state::RunState> {
    let p = part(sh, k, bot).filter(|_| !sh.cfg.fresh)?;
    run_state::load(&file(sh, k, bot, "progress"), run_state::fingerprint(&p.plan))
}

fn connect(sh: &Shared, bot: usize) -> Result<PlayClient, String> {
    let name = &sh.cfg.names[bot];
    let mut c = crate::preflight::join(&sh.cfg.server, name, sh.cfg.version)?;
    crate::preflight::require_creative(&mut c, name, sh.cfg.wait_creative, &mut |m| eprintln!("  [bot{bot}] {m}"))?;
    c.place_delay = sh.cfg.delay;
    c.stop = Some(sh.stop.clone());
    c.land().map_err(|e| e.to_string())?;
    Ok(c)
}

/// Bot 0 decides where the blueprint goes; the others use the same place.
fn decide_offset(sh: &Shared, c: &PlayClient) -> Offset {
    let first = &sh.multi.phases[0];
    let from_files = (0..sh.multi.bots).find_map(|b| saved(sh, 0, b));
    let p0 = first.iter().find(|p| p.bot == 0).map_or((0, 0, 0), |p| p.plan.header.start);
    let o = first[0].plan.header.origin;
    match (from_files, sh.cfg.origin) {
        (Some(s), _) => s.offset,
        (None, Some(w)) => Offset { dx: w.0 - o.0, dy: w.1 - o.1, dz: w.2 - o.2 },
        (None, None) => Offset::between(p0, feet_cell(c.feet)),
    }
}

/// Walk over the open ground to a cell (nothing is built there yet).
fn walk_to(c: &mut PlayClient, goal: (i32, i32, i32)) -> Result<(), String> {
    if feet_cell(c.feet) == goal {
        return Ok(());
    }
    let mut site = Site::new(Terrain::new(goal.1, HashSet::new()));
    let teleports = c.teleports;
    let arrived = site.go_to(c, goal).map_err(|e| e.to_string())?;
    c.idle(Duration::from_millis(500)).map_err(|e| e.to_string())?;
    match arrived && c.teleports == teleports && feet_cell(c.feet) == goal {
        true => Ok(()),
        false => Err(format!("cannot walk over the open ground to {goal:?} (is the way flat and clear?)")),
    }
}

/// Whether to go on waiting at a gate; a stall first stops the whole run.
fn keep_waiting(sh: &Shared, bot: usize) -> bool {
    let since_stop = sh.stopped().then(|| lock(&sh.stopping).get_or_insert_with(Instant::now).elapsed());
    let since_progress = lock(&sh.progress).elapsed();
    match overdue(since_stop, since_progress, STALL_LIMIT + sh.cfg.wait_creative) {
        None => true,
        Some(why) => {
            sh.fail(bot, why.into());
            // after a stall the others get time to stop and arrive
            since_stop.is_none()
        }
    }
}

/// Wait at `gate` while reading packets, so the server does not time this bot out.
/// `false`: the run cannot go on and this bot has to leave.
#[must_use]
fn wait(sh: &Shared, gate: &Gate, bot: usize, client: &mut Option<PlayClient>) -> bool {
    sh.moved_on();
    let passed = gate.wait(&mut || {
        read_while_waiting(sh, bot, client);
        keep_waiting(sh, bot)
    });
    if !passed {
        // a gate was given up, so nobody may go on building
        sh.fail(bot, "stopped waiting for the other bots".into());
        sh.gates().iter().for_each(|g| g.abandon());
    }
    passed
}

fn read_while_waiting(sh: &Shared, bot: usize, client: &mut Option<PlayClient>) {
    match client.as_mut() {
        Some(c) if c.kicked.is_none() => {
            if let Err(e) = c.idle(Duration::from_millis(100)) {
                sh.fail(bot, format!("connection failed while waiting: {e}"));
                *client = None;
            }
        }
        Some(c) => {
            // another bot failed or the survey refused: leaving is no failure of this one
            if c.kicked.as_deref() != Some(crate::builder::STOPPED) {
                sh.fail(bot, format!("removed from the server: {}", c.kicked.clone().unwrap_or_default()));
            }
            *client = None;
        }
        None => std::thread::sleep(Duration::from_millis(20)),
    }
}

/// Walk to the start cell. A bot whose part already ran some steps stays where it is, because it
/// may have rejoined up on the build (the executor walks back over what is built); only from open
/// ground outside its strip, where that cannot find a way, it walks to the start first.
fn to_start(sh: &Shared, bot: usize, c: &mut PlayClient, off: Offset) -> Result<(), String> {
    let Some(p) = part(sh, 0, bot) else { return Ok(()) };
    let start = off.cell(p.plan.header.start);
    let (from, fresh) = (feet_cell(c.feet), saved(sh, 0, bot).is_none_or(|s| s.step == 0));
    if !fresh && (from.1 != start.1 || p.fence.shifted(off.dx, off.dz).has(from.0, from.2)) {
        return Ok(());
    }
    if let Some(origin) = sh.cfg.origin.filter(|_| fresh) {
        site_check::origin_walk(from, start, origin)?;
    }
    walk_to(c, start)
}

/// Where the blueprint goes and what the whole build needs of the world there.
fn lay_out(sh: &Shared, c: &PlayClient) -> Result<(), String> {
    let off = decide_offset(sh, c);
    let saved_part = |k: usize, bot: usize| saved(sh, k, bot).map(|s| (s.step, site::saved_extras(file(sh, k, bot, "extras"))));
    let area = site::area(sh.multi, off, &saved_part)?;
    let o = sh.multi.phases[0][0].plan.header.origin;
    let o = off.pos(BlockPos::new(o.0, o.1, o.2));
    println!("{}", tr!("blueprint origin in the world: {},{},{}", "설계도 원점(월드 좌표): {},{},{}", o.x, o.y, o.z));
    *lock(&sh.area) = Some(Arc::new(area));
    *lock(&sh.offset) = Some(off);
    Ok(())
}

/// Survey this bot's strip of the whole build, from where it stands.
fn look(sh: &Shared, bot: usize, c: &mut PlayClient, off: Offset) -> Result<(), String> {
    let (Some(area), Some(p)) = (lock(&sh.area).clone(), part(sh, 0, bot)) else { return Ok(()) };
    let fence = p.fence.shifted(off.dx, off.dz);
    let found = site_check::check_where(c, &area, site_check::CHUNK_WAIT, &|x, z| fence.has(x, z)).map_err(|e| e.to_string())?;
    lock(&sh.found).merge(found);
    Ok(())
}

/// Judge the merged survey. Only a build that may start touches the saved state.
fn judge(sh: &Shared) -> Result<(), String> {
    let Some(area) = lock(&sh.area).clone() else { return Ok(()) };
    let found = std::mem::take(&mut *lock(&sh.found));
    if found.is_clear() {
        println!("{}", tr!("site survey: clear", "부지 조사: 이상 없음"));
    } else {
        for line in found.report(&area) {
            println!("{line}");
        }
        if !sh.cfg.force {
            lock(&sh.out).refused = Some(site_check::refusal());
            sh.stop.store(true, Ordering::Relaxed);
            return Ok(());
        }
        println!("{}", tr!("--force: building anyway", "--force: 그래도 건축합니다"));
    }
    if sh.cfg.fresh {
        let dir = &sh.cfg.state_dir;
        let io = |e: std::io::Error| format!("{}: {e}", dir.display());
        std::fs::remove_dir_all(dir).map_err(io)?;
        files::save(sh.multi, dir).map_err(io)?;
    }
    *lock(&sh.keep) = found.keep;
    Ok(())
}

pub(super) fn bot_main(sh: &Shared, bot: usize) {
    let mut client = connect(sh, bot).map_err(|e| sh.fail(bot, e)).ok();
    if !wait(sh, &sh.joined, bot, &mut client) {
        return;
    }
    if let (0, Some(c), false) = (bot, &client, sh.stopped()) {
        if let Err(e) = lay_out(sh, c) {
            sh.fail(bot, e);
        }
    }
    if !wait(sh, &sh.offset_known, bot, &mut client) {
        return;
    }
    let off = *lock(&sh.offset);
    if let (Some(c), Some(off), false) = (client.as_mut(), off, sh.stopped()) {
        if let Err(e) = to_start(sh, bot, c, off).and_then(|()| look(sh, bot, c, off)) {
            // a walk cut short because another bot failed adds nothing
            if !sh.stopped() {
                sh.fail(bot, e);
            }
        }
    }
    if !wait(sh, &sh.looked, bot, &mut client) {
        return;
    }
    if bot == 0 && !sh.stopped() {
        if let Err(e) = judge(sh) {
            sh.fail(bot, e);
        }
    }
    if !wait(sh, &sh.judged, bot, &mut client) {
        return;
    }
    let phases = sh.multi.phases.len();
    for k in 0..phases {
        if let (Some(c), Some(off), Some(p), false) = (client.as_mut(), off, part(sh, k, bot), sh.stopped()) {
            if let Err(e) = run_part(sh, bot, k, p, c, off) {
                sh.fail(bot, e);
            }
        }
        // a bot with nothing more to do leaves, so nobody stands in the way of the next phase
        if (k + 1..phases).all(|j| part(sh, j, bot).is_none()) {
            client = None;
        }
        if !wait(sh, &sh.phase_end, bot, &mut client) {
            return;
        }
        if client.is_some() && part(sh, k + 1, bot).is_some() {
            if let Some(c) = client.as_mut() {
                let _ = c.idle(Duration::from_millis(1500));
            }
        }
    }
}

fn run_part(sh: &Shared, bot: usize, k: usize, p: &Part, c: &mut PlayClient, off: Offset) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let say = |m: &str| eprintln!("  [bot{bot}] {m}");
    let fingerprint = run_state::fingerprint(&p.plan);
    let total = p.plan.steps.len();
    let from_step = saved(sh, k, bot).map_or(0, |s| s.step);
    if from_step >= total && total > 0 {
        return Ok(()); // finished in an earlier run
    }
    let progress = file(sh, k, bot, "progress");
    run_state::save(&progress, fingerprint, from_step, off).map_err(io)?;
    let prebuilt = sh.standing(k);
    if from_step == 0 && feet_cell(c.feet) != off.cell(p.plan.header.start) {
        // joined again for a later phase: get to where the previous phases left this bot
        let mut world = World::new(p.plan.header.origin.1, p.plan.header.start);
        world.preload(&prebuilt);
        let mut extras = Extras::open(Some(file(sh, k, bot, "extras")), true);
        if !exec_repair::return_to(c, &world, off, &mut extras, &mut |m| say(m)).map_err(io)? {
            return Err(format!("no way over the finished blocks to {:?}", p.plan.header.start));
        }
    }
    if !sh.cfg.walk {
        c.set_sprint(true).map_err(io)?;
    }
    let opts = Opts {
        verify: true,
        from_step,
        offset: Some(off),
        extras_file: Some(file(sh, k, bot, "extras")),
        refit: Vec::new(),
        keep: lock(&sh.keep).clone(),
        demolition: None,
        strip: Some((p.fence, prebuilt)),
    };
    let mut on_step = |done: usize, o: Offset| {
        sh.moved_on();
        let _ = run_state::save(&progress, fingerprint, done, o);
    };
    let report = exec::run(c, &p.plan, &opts, &mut |m| say(m), &mut on_step).map_err(|e| match &c.kicked {
        Some(r) => format!("removed from the server: {r}"),
        None => format!("connection failed: {e}"),
    })?;
    let stopped = report.kicked.as_deref() == Some(crate::builder::STOPPED);
    let (steps, aborted, kicked) = (report.steps_done, report.aborted.clone(), report.kicked.clone());
    say(&format!("phase {}: {} placed, {} repaired, {} missing, {} differing, {:.0} s", k + 1, report.placed, report.repaired, report.missing.len(), report.differs.len(), report.elapsed.as_secs_f64()));
    lock(&sh.out).reports.push((k, bot, report));
    match (kicked, aborted) {
        (Some(_), _) if stopped => Ok(()),
        (Some(r), _) => Err(format!("removed from the server: {r}")),
        (_, Some(a)) => Err(format!("stopped: {a}")),
        _ if steps < total => Err(format!("stopped after step {steps} of {total}")),
        _ => Ok(()),
    }
}
