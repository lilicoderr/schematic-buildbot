//! Combat trials on a disposable test server, driven over stdin by a harness: `equip`,
//! `fight <seconds>`, `recover`, `quit`. Each answer is one line starting with `>`.
//! Usage: `cargo run --example combat_trial -- 127.0.0.1:25569 [name] [--trace]`

use mc_bot::survival::act::error::{fail, Result};
use mc_bot::survival::combat::fighter::Fighter;
use mc_bot::survival::combat::kit;
use mc_bot::world::Vec3;
use std::io::{BufRead, Write};
use std::sync::mpsc::{channel, TryRecvError};

fn say(line: String) {
    println!("> {line}");
    let _ = std::io::stdout().flush();
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let addr = args.first().cloned().unwrap_or_else(|| "127.0.0.1:25569".into());
    let name = args.get(1).cloned().unwrap_or_else(|| "fighter".into());
    let Some((host, port)) = addr.rsplit_once(':') else { return fail("address must be host:port") };
    // a disposable local server only, never the usual port
    if host != "127.0.0.1" || port == "25565" {
        return fail("combat trials run only against a local test server");
    }
    // the same clock as the server (`tick rate N` there): `--tick-rate N`, 20 by default
    if let Some(i) = args.iter().position(|a| a == "--tick-rate") {
        let rate: u32 = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(0);
        mc_bot::tick::set_rate(rate).or_else(fail)?;
    }
    let mut f = Fighter::join(&addr, host, port.parse().map_err(std::io::Error::other)?, &name)?;
    f.trace = args.iter().any(|a| a == "--trace");
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    say("joined".into());
    let mut death: Option<Vec3> = None;
    loop {
        let line = match rx.try_recv() {
            Ok(line) => line,
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => {
                // a death while waiting is handled by the next command; a waiting bot still falls
                let _ = f.hold();
                continue;
            }
        };
        let mut words = line.split_whitespace();
        match words.next() {
            Some("equip") => {
                f.hands.idle(std::time::Duration::from_millis(500))?;
                kit::equip_all(&mut f.hands)?;
                match mc_bot::survival::combat::ready::stock_bow(&mut f.hands) {
                    Ok(made) => say(format!("bow stock made={made:?} bow={} arrows={}", f.hands.count_of("bow"), kit::arrows(&f.hands))),
                    Err(e) => say(format!("bow stock failed: {e}")),
                }
                f.since_swing = 0;
                f.stats = Default::default();
                say(format!("ready armor={} shield={} held={:?}", kit::armor_points(&f.hands), kit::has_shield(&f.hands), kit::held(&f.hands)));
            }
            Some("fight") => {
                let secs = words.next().and_then(|s| s.parse().ok()).unwrap_or(60);
                let r = f.fight(std::time::Duration::from_secs(secs))?;
                death = r.death;
                let s = r.stats;
                say(format!(
                    "result outcome={:?} health={:.1} taken={:.1} kills={} swings={} hits={} blocks={} ticks={} flights={} blasts={} deadends={} walled={} slowest_ms={}",
                    r.outcome, r.health, s.damage_taken, s.kills, s.swings, s.hits, s.blocks, s.ticks, s.flights, s.blasts_fled, s.dead_end_entries, s.walled_in, f.slowest.as_millis()
                ));
            }
            Some("idle") => {
                // the control: the bot stands still and never swings or raises the shield
                let secs = words.next().and_then(|s| s.parse().ok()).unwrap_or(30);
                f.stats = Default::default();
                let start = std::time::Instant::now();
                let end = start + std::time::Duration::from_secs(secs);
                let mut outcome = "timeup";
                while std::time::Instant::now() < end {
                    f.sense();
                    if f.tracker.died {
                        outcome = "died";
                        death = Some(f.body.feet);
                        break;
                    }
                    let _ = f.hold();
                }
                let s = f.stats.clone();
                say(format!(
                    "result mode=idle outcome={outcome} health={:.1} taken={:.1} kills={} secs={:.1}",
                    f.hands.vitals.health,
                    s.damage_taken,
                    s.kills,
                    start.elapsed().as_secs_f32()
                ));
            }
            Some("recover") => match death.take() {
                Some(at) => match f.recover(at) {
                    Ok(n) => say(format!("recovered {n}")),
                    Err(e) => say(format!("recover failed: {e}")),
                },
                None => say("recovered nothing (no death)".into()),
            },
            Some("quit") => break,
            _ => say("unknown command".into()),
        }
    }
    Ok(())
}
