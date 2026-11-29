//! The survival command refuses to start unless it was told where it may dig.

use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_build-bot")).args(args).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn survival_needs_a_place_to_dig() {
    // port 1 would refuse a connection; the command must not get that far
    let base = ["survival", "--want", "dirt=1", "127.0.0.1:1", "--lang", "en"];
    let (ok, text) = run(&base);
    assert!(!ok && text.contains("--gather-area") && !text.contains("cannot join"), "{text}");
    let both = [&base[..], &["--gather-area", "0,0,9,9", "--allow-gather-anywhere"]].concat();
    assert!(run(&both).1.contains("not both"));
    let (ok, text) = run(&[&base[..], &["--allow-gather-anywhere", "--state", "never.state"]].concat());
    assert!(!ok && text.contains("MAY DAMAGE BUILDS") && text.contains("cannot join"), "{text}");
    let ko = ["survival", "--want", "dirt=1", "127.0.0.1:1", "--lang", "ko", "--allow-gather-anywhere"];
    assert!(run(&ko).1.contains("건축물"));
}

#[test]
fn live_portal_and_cast_need_a_place_to_dig() {
    for what in ["portal", "cast"] {
        let (ok, text) = run(&["nether", what, "127.0.0.1:1", "--live-untested", "--lang", "en"]);
        assert!(!ok && text.contains("--gather-area"), "{text}");
    }
}
