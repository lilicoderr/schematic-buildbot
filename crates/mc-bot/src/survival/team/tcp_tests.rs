//! Real sockets on 127.0.0.1 (an OS-chosen port), several client threads, one coordinator thread.

use super::board::{TaskKind, TaskState};
use super::coord::Coordinator;
use super::msg::{Msg, Reply};
use super::remote::RemoteView;
use super::tcp::{bind_local, check_port, connect_local, parse_port, serve_loop, Server};
use super::transport::Transport;
use super::view::TeamView;
use super::{Caps, Role};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn game_ports_are_refused() {
    assert!(check_port(25565).is_err());
    assert!(check_port(25575).is_err());
    assert!(parse_port("25565").is_err());
    assert!(parse_port("abc").is_err());
    assert!(bind_local(25575).is_err());
    assert!(connect_local(25565).is_err());
    assert_eq!(parse_port(" 40123 ").unwrap(), 40123);
}

fn start(coord: Coordinator) -> (u16, Arc<AtomicBool>, std::thread::JoinHandle<Coordinator>) {
    let mut server = Server::new(bind_local(0).unwrap());
    let port = server.port().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let h = std::thread::spawn(move || {
        let mut coord = coord;
        serve_loop(&mut coord, &mut server, &flag, 10).unwrap();
        coord
    });
    (port, stop, h)
}

fn ask(t: &mut impl Transport, m: &Msg) -> Reply {
    let line = super::tcp::request(t, &m.encode(), Duration::from_secs(3)).unwrap().expect("no reply");
    Reply::decode(&line).expect("bad reply")
}

#[test]
fn four_bot_threads_finish_the_board_over_sockets() {
    let mut co = Coordinator::new(None);
    for i in 0..6 {
        co.board.post(TaskKind::Build, Role::Builder, 5, (i, 0, 0), "b");
        co.board.post(TaskKind::Gather, Role::Miner, 3, (i, 0, 1), "m");
    }
    co.ledger.set_need("cobblestone", 100);
    let (port, stop, server) = start(co);
    let clients: Vec<_> = (1..=4u32)
        .map(|id| {
            std::thread::spawn(move || {
                let caps = Caps { pickaxe: true, sword: id == 4, ..Caps::default() };
                let mut t = connect_local(port).unwrap();
                assert!(matches!(ask(&mut t, &Msg::Hello { bot: id, caps }), Reply::Role { .. }));
                let (mut done, mut idle) = (0, 0);
                while idle < 60 {
                    ask(&mut t, &Msg::Beat { bot: id, caps });
                    match ask(&mut t, &Msg::Claim { bot: id }) {
                        Reply::Task { id: task, .. } => {
                            idle = 0;
                            assert_eq!(ask(&mut t, &Msg::Done { bot: id, task }), Reply::Ok);
                            done += 1;
                        }
                        _ => {
                            idle += 1;
                            std::thread::sleep(Duration::from_millis(5));
                        }
                    }
                }
                ask(&mut t, &Msg::Bye { bot: id });
                done
            })
        })
        .collect();
    let total: i32 = clients.into_iter().map(|c| c.join().unwrap()).sum();
    stop.store(true, Ordering::Relaxed);
    let co = server.join().unwrap();
    assert_eq!(total, 12, "every task done exactly once");
    assert!(co.board.tasks().all(|t| t.state == TaskState::Done));
}

#[test]
fn remote_view_reports_threats_and_calls_for_help() {
    let mut co = Coordinator::new(None);
    co.board.post(TaskKind::Build, Role::Builder, 5, (0, 0, 0), "b");
    let (port, stop, server) = start(co);
    let wait = Duration::from_secs(3);
    let mut a = RemoteView::new(connect_local(port).unwrap(), 1, wait);
    let mut b = RemoteView::new(connect_local(port).unwrap(), 2, wait);
    let caps = Caps { sword: true, ..Caps::default() };
    a.hello(caps);
    b.hello(caps);
    assert!(a.my_role().is_some() && b.my_role().is_some());
    a.report_threat("zombie", (10, 64, 10), 4);
    let seen = b.nearest_threats((12, 64, 10), 20, 5);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].kind, "zombie");
    assert!(b.nearest_threats((500, 64, 500), 20, 5).is_empty());
    assert!(a.call_for_help((10, 64, 10), 3));
    a.help_over();
    stop.store(true, Ordering::Relaxed);
    let co = server.join().unwrap();
    assert!(co.help.requests().is_empty());
}
