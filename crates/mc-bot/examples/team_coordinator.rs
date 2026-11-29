//! The team's coordinator process (127.0.0.1 only; never ports 25565/25575).
//! Usage: `cargo run --example team_coordinator -- <port> [--gather x,y,z[:label]]
//! [--build x,y,z[:label]] [--need item=n] [--tick-ms N]`. Stop it with Ctrl+C.

use mc_bot::survival::team::cli::parse_coordinator;
use mc_bot::survival::team::coord::Coordinator;
use mc_bot::survival::team::tcp::{bind_local, serve_loop, Server};
use std::sync::atomic::AtomicBool;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = parse_coordinator(&args).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    let mut coord = Coordinator::new(None);
    for (kind, role, pos, label) in &a.tasks {
        let id = coord.board.post(*kind, *role, 5, *pos, label);
        println!("task {id}: {kind:?} for {} at {pos:?} {label}", role.name());
    }
    for (item, n) in &a.needs {
        coord.ledger.set_need(item, *n);
    }
    let listener = bind_local(a.port).unwrap_or_else(|e| {
        eprintln!("cannot listen on 127.0.0.1:{}: {e}", a.port);
        std::process::exit(1);
    });
    let mut server = Server::new(listener);
    println!("coordinator listening on 127.0.0.1:{}", a.port);
    let stop = AtomicBool::new(false);
    if let Err(e) = serve_loop(&mut coord, &mut server, &stop, a.tick_ms) {
        eprintln!("coordinator stopped: {e}");
        std::process::exit(1);
    }
}
