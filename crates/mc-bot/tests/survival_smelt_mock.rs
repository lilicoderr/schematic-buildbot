//! A scripted furnace that never finishes: the bot must give up, take its input and fuel back
//! and say it failed. With a full inventory it must not even start.

#[allow(dead_code)]
mod mock;

use mc_bot::survival::act::ids as sid;
use mc_bot::survival::act::slot::write_plain;
use mc_bot::survival::act::smelt::Smelt;
use mc_bot::survival::act::Hands;
use mc_bot::version;
use mc_proto::buf::PacketBuf;
use mock::{ids, Peer};
use std::net::TcpListener;
use std::time::Duration;

type Stack = Option<(i32, i32)>;
const FURNACE_AT: (i32, i32, i32) = (2, -60, 0);

fn content(p: &mut Peer, window: u8, slots: &[Stack], cursor: Stack) {
    let mut b = PacketBuf::new();
    b.write_u8(window);
    b.write_varint(1);
    b.write_varint(slots.len() as i32);
    for s in slots.iter().chain([&cursor]) {
        write_plain(&mut b, *s);
    }
    p.send(sid::CB_CONTAINER_SET_CONTENT, &b);
}

/// Serve until the bot leaves; returns the furnace window (3 slots, then the 36 of the player).
fn serve(listener: TcpListener, held: Vec<(usize, i32, i32)>) -> Vec<Stack> {
    let state = version::DEFAULT.tables.default_state("furnace").unwrap();
    let mut p = Peer::accept(listener, (0, -60, 0));
    p.flat_world(-61, &[(FURNACE_AT, state)]);
    let mut window = vec![None; 39];
    let mut player = vec![None; 46];
    for (slot, item, count) in held {
        player[slot] = Some((item, count));
        window[slot - 6] = Some((item, count)); // 9.. maps to 3..
    }
    content(&mut p, 0, &player, None);
    let (mut cursor, mut teleport): (Stack, i32) = (None, 2);
    while let Some((id, mut body)) = p.recv() {
        if id == ids().sb_play_move_player_pos {
            let at = [body.read_f64(), body.read_f64(), body.read_f64()].map(Result::unwrap);
            if at[1] < -60.0 - 1e-6 {
                p.teleport((0, -60, 0), teleport);
                teleport += 1;
            }
        } else if id == sid::SB_USE_ITEM_ON {
            let mut open = PacketBuf::new();
            open.write_varint(1);
            open.write_varint(sid::MENU_FURNACE);
            p.send(sid::CB_OPEN_SCREEN, &open);
            content(&mut p, 1, &window, cursor);
        } else if id == sid::SB_CONTAINER_CLICK {
            body.read_u8().unwrap();
            body.read_varint().unwrap();
            let slot = body.read_i16().unwrap() as usize;
            let (button, kind) = (body.read_u8().unwrap(), body.read_varint().unwrap());
            match (kind, button) {
                (0, 0) => std::mem::swap(&mut cursor, &mut window[slot]),
                (0, 1) => {
                    let (item, count) = cursor.expect("right click needs a cursor");
                    window[slot] = Some((item, window[slot].map_or(0, |s| s.1) + 1));
                    cursor = (count > 1).then_some((item, count - 1));
                }
                (1, _) => {
                    let free = (3..39).find(|&i| window[i].is_none()).unwrap();
                    window[free] = window[slot].take();
                }
                other => panic!("unexpected click {other:?}"),
            }
            content(&mut p, 1, &window, cursor);
        }
    }
    window
}

fn run(held: Vec<(usize, i32, i32)>) -> (String, i32, i32, Vec<Stack>) {
    let _bound = mock::watchdog(90);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || serve(listener, held));
    let mut bot = Hands::join(&format!("127.0.0.1:{port}"), "127.0.0.1", port, "Mock").unwrap();
    bot.idle(Duration::from_millis(500)).unwrap();
    bot.smelt_limit = Duration::from_millis(600);
    let job = Smelt { input: "cobblestone", count: 2, fuel: "oak_planks", fuel_count: 2, output: "stone" };
    let at = mc_bot::world::BlockPos::new(FURNACE_AT.0, FURNACE_AT.1, FURNACE_AT.2);
    let err = bot.smelt(at, job).unwrap_err().to_string();
    let left = (bot.count_of("cobblestone"), bot.count_of("oak_planks"));
    drop(bot);
    (err, left.0, left.1, server.join().unwrap())
}

fn item(name: &str) -> i32 {
    version::DEFAULT.tables.item_id(name).unwrap()
}

#[test]
fn a_timeout_takes_everything_back() {
    let (err, cobble, planks, window) = run(vec![(36, item("cobblestone"), 2), (37, item("oak_planks"), 2)]);
    assert!(err.contains("did not finish"), "{err}");
    assert_eq!((cobble, planks), (2, 2));
    assert!(window[..3].iter().all(Option::is_none), "left in the furnace: {:?}", &window[..3]);
}

#[test]
fn a_full_inventory_never_starts_and_never_succeeds() {
    let mut held = vec![(36, item("cobblestone"), 64), (37, item("oak_planks"), 64)];
    held.extend((9..45).filter(|s| *s != 36 && *s != 37).map(|s| (s, item("dirt"), 64)));
    let (err, cobble, planks, _) = run(held);
    assert!(err.contains("no room"), "{err}");
    assert_eq!((cobble, planks), (64, 64));
}
