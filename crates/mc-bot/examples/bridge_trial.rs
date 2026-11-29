//! Bridge and clutch trials on a disposable local test server, driven over stdin:
//! `bridge <dir> <n> [safe|speed|max] [shield] [telly] [cooldown]`, `clutch test`, `quit`.
//! dir: n s e w ne nw se sw (north is -z). Each answer is one line starting with `>`.
//! Usage: `cargo run --example bridge_trial -- 127.0.0.1:25569 [name] [--trace]`
//! `--trace` prints the per-tick state of every bridge to stderr.

use mc_bot::survival::act::error::{fail, Result};
use mc_bot::survival::combat::fighter::Fighter;
use mc_bot::survival::moves::bridge::{Mode, Opts};
use mc_bot::survival::moves::clutch::Dim;
use mc_bot::survival::moves::knock::Recovery;
use mc_bot::survival::moves::live;
use std::io::{BufRead, Write};
use std::sync::mpsc::{channel, TryRecvError};

fn say(line: String) {
    println!("> {line}");
    let _ = std::io::stdout().flush();
}

fn dir_of(s: &str) -> Option<(i32, i32)> {
    Some(match s {
        "n" => (0, -1),
        "s" => (0, 1),
        "e" => (1, 0),
        "w" => (-1, 0),
        "ne" => (1, -1),
        "nw" => (-1, -1),
        "se" => (1, 1),
        "sw" => (-1, 1),
        _ => return None,
    })
}

fn died(f: &Fighter) -> bool {
    f.hands.client.is_dead() || f.hands.vitals.health <= 0.0 || matches!(f.hands.client.kicked.as_deref(), Some("died") | Some("사망"))
}

/// The bot's own death: respawn and say so (`> died respawned=true|false`).
fn come_back(f: &mut Fighter) {
    let ok = live::revive(f).unwrap_or(false);
    say(format!("died respawned={ok}"));
}

fn main() -> Result<()> {
    let trace = std::env::args().any(|a| a == "--trace");
    live::TRACE.store(trace, std::sync::atomic::Ordering::Relaxed);
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--trace").collect();
    let addr = args.first().cloned().unwrap_or_else(|| "127.0.0.1:25569".into());
    let name = args.get(1).cloned().unwrap_or_else(|| "bridger".into());
    let Some((host, port)) = addr.rsplit_once(':') else { return fail("address must be host:port") };
    // a disposable local server only, never the usual port
    if host != "127.0.0.1" || port == "25565" {
        return fail("bridge trials run only against a local test server");
    }
    let mut f = Fighter::join(&addr, host, port.parse().map_err(std::io::Error::other)?, &name)?;
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    say("joined".into());
    loop {
        let line = match rx.try_recv() {
            Ok(line) => line,
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => {
                if f.hold().is_err() && died(&f) {
                    come_back(&mut f);
                }
                continue;
            }
        };
        if trace {
            eprintln!("cmd: {line} dead={} health={:.1}", died(&f), f.hands.vitals.health);
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.first().copied() {
            Some("bridge") => {
                let (Some(dir), Some(n)) = (w.get(1).and_then(|d| dir_of(d)), w.get(2).and_then(|n| n.parse::<i32>().ok())) else {
                    say("usage: bridge <dir> <n> [safe|speed|max] [shield] [telly] [cooldown]".into());
                    continue;
                };
                let mode = match w.get(3).copied() {
                    Some("speed") => Mode::Speed,
                    Some("max") => Mode::Max,
                    _ => Mode::Safe,
                };
                let has = |k: &str| w.iter().skip(3).any(|x| *x == k);
                let opts = Opts { mode, shield: has("shield"), telly: has("telly"), respect_client_cooldown: has("cooldown"), ..Opts::default() };
                let t0 = std::time::Instant::now();
                match live::bridge(&mut f, dir, n, opts, false, Dim::Overworld) {
                    Ok(r) => say(format!(
                        "bridge done={} placed={} ticks={} secs={:.1} fell_back={} clutches={} saves={} reason={}",
                        r.done, r.placed, r.ticks, t0.elapsed().as_secs_f64(), r.fell_back, r.clutches, r.saves, if r.reason.is_empty() { "-" } else { r.reason }
                    )),
                    Err(e) if died(&f) => {
                        say(format!("bridge failed: {e}"));
                        come_back(&mut f);
                    }
                    Err(e) => say(format!("bridge failed: {e}")),
                }
            }
            Some("clutch") => {
                let mut rec = Recovery { fell_from: f.body.feet.y, ..Recovery::default() };
                let mut acted = 0;
                for _ in 0..200 {
                    match live::clutch_tick(&mut f, &mut rec, Dim::Overworld) {
                        Ok(true) => acted += 1,
                        Ok(false) => break,
                        Err(e) => {
                            say(format!("clutch failed: {e}"));
                            break;
                        }
                    }
                }
                say(format!("clutch ticks={acted} clutches={} health={:.1}", rec.clutches, f.hands.vitals.health));
            }
            Some("quit") => break,
            _ => say("unknown command".into()),
        }
    }
    Ok(())
}
