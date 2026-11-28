//! Feature combinations of the `build-bot` binary against mock servers: survey, `--fresh`,
//! `--rotate`, `undo`, `--bots`, and command lines that must never act on a misread option.

#[allow(dead_code)]
mod mock;
mod qa_mock;
use qa_mock::*;
use std::net::TcpListener;
use std::thread;

fn build_ok(dir: &Dir, extra: &[&str]) -> (String, Cells) {
    let (l, addr) = listen();
    let server = build_on(l, Cells::new(), 0);
    let (ok, out) = dir.build(&addr, extra);
    let (placed, _) = server.join().unwrap();
    assert!(ok, "{out}");
    assert_eq!(placed.len(), BLOCKS);
    (addr, placed)
}

fn undo_removes(dir: &Dir, placed: &Cells) {
    let (l, addr) = listen();
    let server = session(l, placed.clone(), 0);
    let (ok, out) = dir.run(&["undo", &dir.plan_path(), &addr]);
    assert!(ok, "{out}");
    assert_eq!(&server.join().unwrap().1, placed, "{out}");
}

#[test]
fn undo_after_a_rotated_build_removes_exactly_what_was_placed() {
    let dir = Dir::new("rotated");
    let (_, placed) = build_ok(&dir, &["--rotate", "90", "--mirror", "x"]);
    undo_removes(&dir, &placed);
}

#[test]
fn undo_after_an_interrupted_build_includes_the_block_in_flight() {
    let dir = Dir::new("interrupted");
    let (l, addr) = listen();
    let server = build_on(l, Cells::new(), 4);
    let (ok, out) = dir.build(&addr, &[]);
    let (placed, _) = server.join().unwrap();
    assert!(!ok && placed.len() >= 4, "{out}");
    undo_removes(&dir, &placed);
}

#[test]
fn another_transform_never_resumes_an_unfinished_build() {
    let dir = Dir::new("transform");
    let (l, addr) = listen();
    let server = build_on(l, Cells::new(), 4);
    assert!(!dir.build(&addr, &[]).0);
    server.join().unwrap();
    // the same address, so only the transform or origin differs: refused after the version ping
    for other in [["--rotate", "180"], ["--origin", "20,65,20"]] {
        let l = TcpListener::bind(&addr).unwrap();
        let server = thread::spawn(move || status(&l));
        let (ok, out) = dir.build(&addr, &other);
        server.join().unwrap();
        assert!(!ok && out.contains("unfinished build of this schematic"), "{out}");
    }
    assert_eq!(dir.state("plan.progress").len(), 1);
}

#[test]
fn a_refused_survey_records_nothing() {
    let dir = Dir::new("refused");
    let theirs: Cells = (0..6).flat_map(|x| (0..6).map(move |z| (SPAWN.0 + x, SPAWN.1 + 1, SPAWN.2 + z))).collect();
    let (l, addr) = listen();
    let server = build_on(l, theirs, 0);
    let (ok, out) = dir.build(&addr, &[]);
    let (placed, dug) = server.join().unwrap();
    assert!(!ok && out.contains("site is not clear"), "{out}");
    assert!(placed.is_empty() && dug.is_empty());
    assert!(dir.state("plan.progress").is_empty() && dir.state("plan.offset").is_empty(), "{out}");
}

#[test]
fn fresh_keeps_the_finished_build_undoable_when_the_survey_refuses() {
    let dir = Dir::new("fresh");
    let (addr, placed) = build_ok(&dir, &[]);
    let offset = std::fs::read_to_string(&dir.state("plan.offset")[0]).unwrap();
    let server = build_on(TcpListener::bind(&addr).unwrap(), placed.clone(), 0);
    let (ok, out) = dir.build(&addr, &["--fresh"]);
    server.join().unwrap();
    assert!(!ok && out.contains("site is not clear"), "{out}");
    assert_eq!(dir.state("done").len(), 1);
    assert!(dir.state("plan.progress").is_empty());
    assert_eq!(std::fs::read_to_string(&dir.state("plan.offset")[0]).unwrap(), offset);

    // another origin than the recorded one is refused before connecting
    let (ok, out) = dir.run(&["undo", &dir.plan_path(), "127.0.0.1:1", "--origin", "0,65,0"]);
    assert!(!ok && out.contains("does not match"), "{out}");
    undo_removes(&dir, &placed);
}

#[test]
fn unknown_options_never_connect() {
    let dir = Dir::new("options");
    let (l, addr) = listen();
    l.set_nonblocking(true).unwrap();
    assert!(dir.run(&["slice", "shape.txt", "-o", "p.bbplan"]).0);
    for command in ["undo", "run"] {
        let (ok, out) = dir.run(&[command, "p.bbplan", &addr, "--dry-run"]);
        assert!(!ok && out.contains("unknown option --dry-run"), "{out}");
    }
    assert!(l.accept().is_err(), "nothing connected");
}

#[test]
fn bots_refuse_what_they_cannot_check() {
    let dir = Dir::new("bots");
    let (ok, out) = dir.build("127.0.0.1:1", &["--bots", "9"]);
    assert!(!ok && out.contains("--bots must be 1 to 4"), "{out}");
    let (l, addr) = listen();
    let server = thread::spawn(move || status(&l));
    let (ok, out) = dir.build(&addr, &["--bots", "2"]);
    server.join().unwrap();
    assert!(!ok && out.contains("does not run the site survey"), "{out}");
    // undo says it cannot take a part plan down, before connecting
    std::fs::write(dir.0.join("multi.txt"), "").unwrap();
    assert!(dir.run(&["slice", "shape.txt", "-o", "part.bbplan"]).0);
    let (ok, out) = dir.run(&["undo", "part.bbplan", "127.0.0.1:1"]);
    assert!(!ok && out.contains("--bots build"), "{out}");
}

#[test]
fn every_command_has_help() {
    let dir = Dir::new("help");
    for cmd in ["build", "slice", "simulate", "run", "ui", "undo", "materials", "survival-plan"] {
        let (ok, out) = dir.run(&[cmd, "--help"]);
        assert!(ok && out.contains("build-bot"), "{cmd}: {out}");
    }
}
