//! The scripted server of `survival_act_mock`.

use crate::mock::{ids, Peer};
use mc_bot::survival::act::ids as sid;
use mc_bot::version;
use mc_proto::buf::PacketBuf;
use std::net::TcpListener;
use std::time::{Duration, Instant};

mod menu;

const GROUND: i32 = -61;
const LOG_AT: (i32, i32, i32) = (3, -60, 0);
const DROP: i32 = 77;

#[derive(Debug, Default)]
pub struct Seen {
    pub dig_time: Option<Duration>,
    pub clicks: u32,
    pub closed: u32,
}

pub fn run(listener: TcpListener, log: i32, planks: i32) -> Seen {
    let state = version::DEFAULT.tables.default_state("oak_log").unwrap();
    let mut p = Peer::accept(listener, (0, -60, 0));
    // a wild tree to the gathering rules: soil under the log, natural leaves above it
    let named = |n: &str| version::DEFAULT.tables.default_state(n).unwrap();
    let leaves = named("oak_leaves");
    let mut tree = vec![(LOG_AT, state), ((LOG_AT.0, GROUND, LOG_AT.2), named("grass_block"))];
    tree.extend([(2, 0), (3, 0), (4, 0), (3, 1)].map(|(x, z)| ((x, LOG_AT.1 + 2, z), leaves)));
    p.flat_world(GROUND, &tree);
    let mut inv = menu::Menu::new(log, planks);
    inv.send_all(&mut p);
    let (mut seen, mut started, mut lying, mut teleport) = (Seen::default(), None, false, 2);
    while let Some((id, mut body)) = p.recv() {
        if id == ids().sb_play_move_player_pos || id == ids().sb_play_move_player_pos_rot {
            let at = [body.read_f64(), body.read_f64(), body.read_f64()].map(Result::unwrap);
            if at[1] < f64::from(GROUND + 1) - 1e-6 {
                // the floor: push the bot back up like the real server
                p.teleport((at[0].floor() as i32, GROUND + 1, at[2].floor() as i32), teleport);
                teleport += 1;
            } else if lying && (at[0] - 3.5).abs() < 1.4 && (at[2] - 0.5).abs() < 1.4 {
                lying = false;
                take_drop(&mut p);
                inv.give(&mut p, 36, log, 1);
            }
        } else if id == sid::SB_PLAYER_ACTION {
            let status = body.read_varint().unwrap();
            body.read_position().unwrap();
            body.read_u8().unwrap();
            let sequence = body.read_varint().unwrap();
            if status == 0 {
                started = Some(Instant::now());
            } else if status == 2 {
                let held: Duration = started.expect("stop after start").elapsed();
                seen.dig_time = Some(held);
                if held >= Duration::from_millis(2100) {
                    p.block_update(LOG_AT, 0);
                    spawn_drop(&mut p, log);
                    lying = true;
                }
                p.ack(sequence);
            }
        } else if id == sid::SB_CONTAINER_CLICK {
            seen.clicks += 1;
            inv.click(&mut p, &mut body);
        } else if id == sid::SB_CONTAINER_CLOSE {
            seen.closed += 1;
        }
    }
    seen
}

fn spawn_drop(p: &mut Peer, item: i32) {
    let mut add = PacketBuf::new();
    add.write_varint(DROP);
    add.write_uuid(5);
    add.write_varint(sid::ENTITY_ITEM);
    for v in [3.5, -59.9, 0.5] {
        add.write_f64(v);
    }
    p.send(sid::CB_ADD_ENTITY, &add);
    let mut data = PacketBuf::new();
    data.write_varint(DROP);
    data.write_u8(8);
    data.write_varint(7);
    for v in [1, item, 0, 0] {
        data.write_varint(v);
    }
    data.write_u8(0xff);
    p.send(sid::CB_SET_ENTITY_DATA, &data);
}

fn take_drop(p: &mut Peer) {
    let mut take = PacketBuf::new();
    for v in [DROP, 0, 1] {
        take.write_varint(v);
    }
    p.send(sid::CB_TAKE_ITEM_ENTITY, &take);
    let mut gone = PacketBuf::new();
    gone.write_varint(1);
    gone.write_varint(DROP);
    p.send(sid::CB_REMOVE_ENTITIES, &gone);
}
