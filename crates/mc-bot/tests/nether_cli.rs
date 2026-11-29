//! `build-bot nether`, offline: plans print, and nothing connects without --live-untested.

use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_build-bot")).args(args).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn dry_runs_and_hints_work_offline() {
    let (ok, text) = run(&["nether", "portal", "--dry-run", "--lang", "en"]);
    assert!(ok && text.contains("light on top of"), "{text}");
    let (ok, text) = run(&["nether", "cast", "--dry-run", "--lang", "ko"]);
    assert!(ok && text.contains("cast obsidian") && text.contains("미검증"), "{text}");
    let (ok, text) = run(&["nether", "hints", "12345", "--count", "1", "--lang", "en"]);
    assert!(ok && text.contains("fortress:"), "{text}");
}

#[test]
fn live_actions_need_the_explicit_flag() {
    // port 1 would refuse a connection; the command must not get that far
    let (ok, text) = run(&["nether", "cast", "127.0.0.1:1", "--lang", "en"]);
    assert!(!ok && text.contains("--live-untested"), "{text}");
    assert!(!run(&["nether", "bogus"]).0);
}
