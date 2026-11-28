//! Helpers of `qa_combos`: one binary runner and mock servers that remember what was placed and dug.

use super::mock::{self, ids, Peer};
use mc_proto::buf::PacketBuf;
use std::collections::BTreeSet;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::thread::{self, JoinHandle};

/// An L of two layers: no rotation of it equals itself.
const SHAPE: &str = "palette S stone\nlayer 0\nSSSS\nS...\nlayer 1\nSSSS\nS...\n";
pub const BLOCKS: usize = 10;
pub const SPAWN: (i32, i32, i32) = (10, 65, 10);
pub type Cells = BTreeSet<(i32, i32, i32)>;
/// (placed, dug)
pub type Session = JoinHandle<(Cells, Cells)>;

pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(test: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("bb-qa-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("shape.txt"), SHAPE).unwrap();
        Dir(d)
    }

    pub fn run(&self, args: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_build-bot")).current_dir(&self.0).args(args).args(["--lang", "en"]).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    }

    pub fn build(&self, addr: &str, extra: &[&str]) -> (bool, String) {
        let mut args = vec!["build", "shape.txt", addr];
        args.extend(extra);
        self.run(&args)
    }

    /// Files of this name in any job folder.
    pub fn state(&self, name: &str) -> Vec<PathBuf> {
        let jobs = std::fs::read_dir(self.0.join(".buildbot")).into_iter().flatten();
        jobs.map(|j| j.unwrap().path().join(name)).filter(|p| p.exists()).collect()
    }

    pub fn plan_path(&self) -> String {
        let plans = self.state("plan.bbplan");
        assert_eq!(plans.len(), 1, "{plans:?}");
        plans[0].to_str().unwrap().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn listen() -> (TcpListener, String) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    (l, addr)
}

pub fn status(l: &TcpListener) {
    let mut p = Peer::raw(l);
    p.recv().expect("handshake");
    p.recv().expect("status request");
    let mut b = PacketBuf::new();
    b.write_string("{\"version\":{\"name\":\"Mock\",\"protocol\":767}}");
    p.send(ids().cb_status_status_response, &b);
}

/// Log a creative bot into a flat world that already holds `world` (as stone).
fn play(l: &TcpListener, world: &Cells) -> Peer {
    let mut p = Peer::in_play(l);
    let mut b = PacketBuf::new();
    b.write_i32(7);
    b.write_u8(0);
    b.write_varint(1);
    b.write_string("minecraft:overworld");
    for v in [20, 8, 8] {
        b.write_varint(v);
    }
    for _ in 0..3 {
        b.write_u8(0);
    }
    b.write_varint(0);
    b.write_string("minecraft:overworld");
    b.write_i64(0);
    b.write_u8(1);
    b.write_u8(0xff);
    p.send(ids().cb_play_login, &b);
    p.teleport(SPAWN, 1);
    let extra: Vec<_> = world.iter().map(|&c| (c, 1u32)).collect();
    p.flat_world(SPAWN.1 - 1, &extra);
    p
}

/// One session; kicks after `kick_after` placements (0: never).
pub fn session(l: TcpListener, world: Cells, kick_after: usize) -> Session {
    thread::spawn(move || {
        let mut p = play(&l, &world);
        drop(l);
        let (mut landed, mut placed, mut dug) = (false, Cells::new(), Cells::new());
        while let Some((id, mut body)) = p.recv() {
            if id == ids().sb_play_move_player_pos {
                let (_, y) = (body.read_f64().unwrap(), body.read_f64().unwrap());
                if !landed && y < SPAWN.1 as f64 - 0.1 {
                    landed = true;
                    p.teleport(SPAWN, 2);
                }
            } else if id == ids().sb_play_use_item_on {
                let (at, face, seq) = mock::read_use_item_on(&mut body);
                let d = mock::FACES[face];
                let cell = (at.0 + d.0, at.1 + d.1, at.2 + d.2);
                placed.insert(cell);
                p.block_update(cell, 1);
                p.ack(seq);
                if placed.len() == kick_after {
                    let mut reason = PacketBuf::new();
                    reason.write_u8(0x08);
                    reason.write_bytes(&[0, 4]);
                    reason.write_bytes(b"Kick");
                    p.send(ids().cb_play_disconnect, &reason);
                }
            } else if id == ids().sb_play_player_action {
                let (at, seq) = mock::read_dig(&mut body);
                dug.insert(at);
                p.block_update(at, 0);
                p.ack(seq);
            }
        }
        (placed, dug)
    })
}

/// A server for one `build` on `l`: the status ping, then one session.
pub fn build_on(l: TcpListener, world: Cells, kick_after: usize) -> Session {
    thread::spawn(move || {
        status(&l);
        session(l, world, kick_after).join().unwrap()
    })
}
