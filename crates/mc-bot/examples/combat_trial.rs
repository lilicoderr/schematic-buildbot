//! Combat trials on a disposable test server, driven over stdin by a harness: `equip`,
//! `fight <seconds>` (the combat engine alone), `survive <seconds>` (the survival wiring: the
//! arbiter over the combat guard, the bot standing still), `recover`, `quit`. Each answer is one
//! line starting with `>`.
//! Usage: `cargo run --example combat_trial -- 127.0.0.1:25569 [name] [--trace]`

use mc_bot::survival::act::error::{fail, Result};
use mc_bot::survival::combat::fighter::Fighter;
use mc_bot::survival::combat::kit;
use mc_bot::survival::combat::mobs::MobKind;
use mc_bot::survival::run::arbiter::Arbiter;
use mc_bot::survival::run::body::Fail;
use mc_bot::survival::run::fight::CombatGuard;
use mc_bot::survival::run::guard::Guard;
use mc_bot::world::Vec3;
use std::io::{BufRead, Write};
use std::sync::mpsc::{channel, TryRecvError};
use std::time::{Duration, Instant};

/// The survival hook alone: the arbiter (over the combat guard) watches the bot while it stands
/// still, until `limit` passes, no skeleton is left within 24 blocks, or the bot dies.
fn survive(f: &mut Fighter, arbiter: &mut Arbiter<CombatGuard>, limit: Duration) -> Result<(&'static str, Option<Vec3>)> {
    let end = Instant::now() + limit;
    let mut calm = 0;
    while Instant::now() < end {
        f.sense();
        if f.tracker.died {
            return Ok(("died", Some(f.body.feet)));
        }
        let feet = f.body.feet;
        let near = f.tracker.mobs().iter().filter(|m| m.kind() == MobKind::Skeleton && m.pos.dist(feet) < 24.0).count();
        calm = if near == 0 { calm + 1 } else { 0 };
        if calm > 40 {
            return Ok(("won", None));
        }
        match arbiter.watch(f) {
            Ok(true) => {}
            Ok(false) => f.hold()?,
            Err(Fail::Died) => return Ok(("died", Some(f.body.feet))),
            Err(Fail::Soft(_)) => {}
            Err(Fail::Lost(s)) => return fail(s),
        }
    }
    Ok(("timeup", None))
}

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
                    "result outcome={:?} health={:.1} taken={:.1} kills={} swings={} ticks={} flights={} blasts={} deadends={} walled={} slowest_ms={}",
                    r.outcome, r.health, s.damage_taken, s.kills, s.swings, s.ticks, s.flights, s.blasts_fled, s.dead_end_entries, s.walled_in, f.slowest.as_millis()
                ));
            }
            Some("survive") => {
                let secs = words.next().and_then(|s| s.parse().ok()).unwrap_or(60);
                // a fresh guard per trial: no fight given up from an earlier trial
                let mut arbiter = Arbiter::new(CombatGuard::default());
                let (outcome, at) = survive(&mut f, &mut arbiter, Duration::from_secs(secs))?;
                death = at.or(death);
                let s = f.stats.clone();
                say(format!(
                    "result mode=survive outcome={outcome} health={:.1} taken={:.1} kills={} swings={} ticks={}",
                    f.hands.vitals.health, s.damage_taken, s.kills, s.swings, s.ticks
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
