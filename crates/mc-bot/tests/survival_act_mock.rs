//! End to end against a scripted survival server: the bot punches a log, the server only
//! accepts a "stop" that is late enough, the drop is walked to, and planks are crafted with
//! clicks that the server answers the vanilla way.

#[allow(dead_code)]
mod mock;
mod survival_mock;

use mc_bot::survival::act::Hands;
use mc_bot::version;
use std::net::TcpListener;
use std::time::Duration;

#[test]
fn punch_a_log_pick_it_up_and_craft_planks() {
    let _bound = mock::watchdog(90);
    let tables = version::DEFAULT.tables;
    let log = tables.item_id("oak_log").unwrap();
    let planks = tables.item_id("oak_planks").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || survival_mock::run(listener, log, planks));

    let mut bot = Hands::join(&format!("127.0.0.1:{port}"), "127.0.0.1", port, "Mock").unwrap();
    bot.idle(Duration::from_millis(500)).unwrap();
    let broken = bot.gather(&["oak_log"], "oak_log", 1).unwrap();
    assert_eq!((broken, bot.count_of("oak_log")), (1, 1));
    assert_eq!(bot.feet().y, -60.0, "stayed on the ground");
    assert_eq!(bot.craft_inventory(&[&["oak_log"]], "oak_planks", 1).unwrap(), 4);
    assert_eq!((bot.count_of("oak_log"), bot.count_of("oak_planks")), (0, 4));
    drop(bot);

    let seen = server.join().unwrap();
    // a log by hand takes 60 ticks
    let held = seen.dig_time.expect("start and stop");
    assert!(held >= Duration::from_millis(2900), "{held:?}");
    assert!(seen.clicks >= 3 && seen.closed >= 1, "{seen:?}");
}
