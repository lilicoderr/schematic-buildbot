//! Walking trials on a disposable test server, driven over stdin: `walk x y z [radius]`, `toward x y z`,
//! `pos`, `quit`. Each answer is one line starting with `>`.
//! Usage: `cargo run --example walk_trial -- 127.0.0.1:25569 [name]` (MCBOT_NAVX=0 turns navx off).

use mc_bot::navx::Goal;
use mc_bot::survival::act::error::{fail, Result};
use mc_bot::survival::act::Hands;
use std::io::BufRead;
use std::time::Instant;

fn say(line: String) {
    println!("> {line}");
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let addr = args.first().cloned().unwrap_or_else(|| "127.0.0.1:25569".into());
    let name = args.get(1).cloned().unwrap_or_else(|| "NavBot".into());
    let Some((host, port)) = addr.rsplit_once(':') else { return fail("address must be host:port") };
    if host != "127.0.0.1" || port == "25565" {
        return fail("walk trials run only against a local test server");
    }
    // MCBOT_TICK_RATE=40 runs the bot at the server's `/tick rate 40` (set before the join)
    if let Ok(rate) = std::env::var("MCBOT_TICK_RATE") {
        mc_bot::tick::set_rate(rate.parse().map_err(std::io::Error::other)?).map_err(std::io::Error::other)?;
    }
    let mut h = Hands::join(&addr, host, port.parse().map_err(std::io::Error::other)?, &name)?;
    say(format!("joined navx={}", std::env::var("MCBOT_NAVX").unwrap_or_else(|_| "default".into())));
    for line in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
        h.idle(std::time::Duration::from_millis(200))?;
        let w: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| w.get(i).and_then(|s| s.parse::<i32>().ok());
        match (w.first().copied(), num(1), num(2), num(3)) {
            (Some("walk"), Some(x), Some(y), Some(z)) => {
                let r = num(4).unwrap_or(60);
                let (t0, tp) = (Instant::now(), h.client.teleports);
                let res = h.walk_within(r, 20_000, &|_, c| c == (x, y, z));
                let at = h.cell();
                say(format!("walk {x} {y} {z} result={res:?} at={at:?} ms={} teleports={}", t0.elapsed().as_millis(), h.client.teleports - tp));
            }
            (Some("toward"), Some(x), Some(y), Some(z)) => {
                let (t0, tp) = (Instant::now(), h.client.teleports);
                let res = h.walk_toward(&Goal::Block((x, y, z)), 12);
                say(format!("toward {x} {y} {z} result={res:?} at={:?} ms={} teleports={}", h.cell(), t0.elapsed().as_millis(), h.client.teleports - tp));
            }
            (Some("pos"), ..) => say(format!("pos {:?} health={:.1}", h.client.feet, h.vitals.health)),
            (Some("quit"), ..) => break,
            _ => say("unknown command".into()),
        }
    }
    Ok(())
}
