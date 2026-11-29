//! The cooperative runner against a mock server: several connections, barriers, a stop when one
//! bot's connection dies, and a resume from the per-bot progress files.

use mc_bot::multi::{partition, runner, MultiPlan};
use mc_bot::schematic::Schematic;
use std::collections::BTreeSet;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

mod mock;
use mock::{ids, Peer};

const SPAWN: (i32, i32, i32) = (0, 65, 0);

/// The blocks standing in the mock world, kept from one run to the next.
type World = Arc<Mutex<BTreeSet<(i32, i32, i32)>>>;

/// One bot's connection: confirms placements and digs, bounces a bot that sinks below the ground,
/// and hangs up at its `die_after`-th click. When one is to die, the others are held at their 5th
/// click until it has, so none can finish its strip first, however slow the machine is; and it
/// hangs up only once another is held, so that one is already building and reports being stopped.
fn serve(listener: TcpListener, die_after: Vec<Option<usize>>, world: World) {
    let mut conns = Vec::new();
    let someone_dies = die_after.iter().any(Option::is_some);
    let died = Arc::new(AtomicBool::new(false));
    let held = Arc::new(AtomicBool::new(false));
    for die in die_after {
        let mut p = Peer::accept(listener.try_clone().unwrap(), SPAWN);
        let standing: Vec<_> = world.lock().unwrap().iter().map(|&c| (c, 1u32)).collect();
        p.flat_world(SPAWN.1 - 1, &standing);
        let (world, died, held) = (world.clone(), died.clone(), held.clone());
        conns.push(thread::spawn(move || {
            let (mut moves, mut clicks) = (0, 0usize);
            while let Some((id, mut body)) = p.recv() {
                if id == ids().sb_play_move_player_pos || id == ids().sb_play_move_player_pos_rot {
                    moves += 1usize;
                    let (_, y) = (body.read_f64().unwrap(), body.read_f64().unwrap());
                    if y < f64::from(SPAWN.1) - 0.01 {
                        p.teleport(SPAWN, moves as i32);
                    }
                } else if id == ids().sb_play_use_item_on {
                    let (at, face, seq) = mock::read_use_item_on(&mut body);
                    let d = mock::FACES[face];
                    clicks += 1;
                    if die.is_some_and(|n| clicks > n) {
                        let end = Instant::now() + Duration::from_secs(60);
                        while !held.load(Ordering::SeqCst) && Instant::now() < end {
                            thread::sleep(Duration::from_millis(10));
                        }
                        died.store(true, Ordering::SeqCst);
                        return;
                    }
                    if someone_dies && die.is_none() && clicks == 5 {
                        held.store(true, Ordering::SeqCst);
                        let end = Instant::now() + Duration::from_secs(60);
                        while !died.load(Ordering::SeqCst) && Instant::now() < end {
                            thread::sleep(Duration::from_millis(10));
                        }
                        // time for the other bot to notice and raise the stop flag; half a
                        // second was not always enough on a loaded CI runner
                        thread::sleep(Duration::from_secs(3));
                    }
                    let cell = (at.0 + d.0, at.1 + d.1, at.2 + d.2);
                    world.lock().unwrap().insert(cell);
                    p.block_update(cell, 1);
                    p.ack(seq);
                } else if id == ids().sb_play_player_action {
                    let (at, seq) = mock::read_dig(&mut body);
                    world.lock().unwrap().remove(&at);
                    p.block_update(at, 0);
                    p.ack(seq);
                }
            }
        }));
    }
    conns.into_iter().for_each(|c| c.join().unwrap());
}

fn plan(bots: usize) -> (Schematic, MultiPlan) {
    let row = "S".repeat(14);
    let schem = Schematic::parse(&format!("palette S stone\nlayer 0\n{row}\nlayer 1\n{row}\n")).unwrap();
    let multi = partition::partition(&schem, (2, 65, 2), 767, bots, &mut |_| {}).unwrap();
    (schem, multi)
}

fn config(port: u16, dir: PathBuf, bots: usize) -> runner::Config {
    runner::Config {
        server: format!("127.0.0.1:{port}"),
        names: (1..=bots).map(|i| format!("Mock{i}")).collect(),
        version: mc_bot::version::active(),
        delay: std::time::Duration::from_millis(1),
        walk: false,
        wait_creative: std::time::Duration::ZERO,
        state_dir: dir,
        origin: None,
        fresh: false,
        force: false,
    }
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bb-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn run_with(multi: &MultiPlan, dir: &std::path::Path, die: Vec<Option<usize>>, world: &World) -> runner::Outcome {
    run_as(multi, dir, die, world, |_| {})
}

fn run_as(multi: &MultiPlan, dir: &std::path::Path, die: Vec<Option<usize>>, world: &World, set: fn(&mut runner::Config)) -> runner::Outcome {
    let _bound = mock::watchdog(150);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let bots = die.len();
    let world = world.clone();
    let server = thread::spawn(move || serve(listener, die, world));
    let mut cfg = config(port, dir.to_path_buf(), bots);
    set(&mut cfg);
    let out = runner::run(multi, &cfg).unwrap();
    server.join().unwrap();
    out
}

#[test]
fn two_bots_build_their_strips_and_pass_the_barriers() {
    let (schem, multi) = plan(2);
    let d = dir("two");
    let out = run_with(&multi, &d, vec![None, None], &World::default());
    let _ = std::fs::remove_dir_all(&d);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert!(out.clean(), "{:?}", out.reports);
    let placed: usize = out.reports.iter().map(|r| r.2.placed).sum();
    assert_eq!(placed, schem.blocks.len());
    assert!(out.reports.iter().all(|r| r.2.placed > 0), "both bots worked");
}

#[test]
fn one_dead_connection_stops_the_others_and_the_rerun_finishes_exactly_the_rest() {
    let (schem, multi) = plan(2);
    let d = dir("resume");
    let world = World::default();
    let first = run_with(&multi, &d, vec![None, Some(9)], &world);
    assert!(first.errors.len() == 1, "exactly one bot failed (the one whose connection died): {:?} {:?}", first.errors, first.reports.iter().map(|r| (r.1, r.2.steps_done, r.2.placed, r.2.kicked.clone(), r.2.aborted.clone())).collect::<Vec<_>>());
    assert!(first.reports.iter().any(|r| r.2.kicked.as_deref() == Some(mc_bot::builder::STOPPED)), "the other bot was stopped");
    // the survey of the second run sees what the first one built and takes it for its own
    let second = run_with(&multi, &d, vec![None, None], &world);
    assert!(second.refused.is_none(), "{:?}", second.refused);
    assert!(second.errors.is_empty(), "{:?}", second.errors);
    let placed_second: usize = second.reports.iter().map(|r| r.2.placed).sum();
    assert!(placed_second > 0 && placed_second < schem.blocks.len(), "the rerun only did the rest: {placed_second} of {}", schem.blocks.len());
    for part in multi.phases.iter().flatten() {
        let file = d.join(format!("phase1-bot{}.progress", part.bot));
        let done = mc_bot::run_state::load(&file, mc_bot::run_state::fingerprint(&part.plan)).map(|s| s.step);
        assert_eq!(done, Some(part.plan.steps.len()), "bot {} finished its plan", part.bot);
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_occupied_site_places_nothing_and_keeps_the_saved_state_even_with_fresh() {
    let (_, multi) = plan(2);
    let (d, empty) = (dir("occupied"), World::default());
    assert!(run_with(&multi, &d, vec![None, None], &empty).clean());
    let progress = d.join("phase1-bot0.progress");
    let before = std::fs::read_to_string(&progress).unwrap();
    // the finished build still stands, and --fresh asks to build over it
    let standing: BTreeSet<_> = empty.lock().unwrap().clone();
    assert!(!standing.is_empty());
    let out = run_as(&multi, &d, vec![None, None], &empty, |c| c.fresh = true);
    assert!(out.refused.as_deref().is_some_and(|r| r.contains("nothing was built") || r.contains("건축하지 않았습니다")), "{out:?}");
    assert!(out.reports.is_empty() && out.errors.is_empty(), "no part ran: {out:?}");
    assert_eq!(*empty.lock().unwrap(), standing, "nothing was placed or dug");
    assert_eq!(std::fs::read_to_string(&progress).unwrap(), before, "a refused run forgets nothing");
    // once the site is cleared, the same command builds afresh
    empty.lock().unwrap().clear();
    let again = run_as(&multi, &d, vec![None, None], &empty, |c| c.fresh = true);
    assert!(again.clean() && again.refused.is_none(), "{again:?}");
    assert!(d.join("multi.txt").exists(), "the plan is saved once the build may start");
    let _ = std::fs::remove_dir_all(&d);
}
