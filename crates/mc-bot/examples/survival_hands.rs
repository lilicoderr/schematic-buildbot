//! Scripted survival run from an empty inventory, for a disposable test server:
//! punch a tree, craft planks/sticks/table, place it, wooden pickaxe, mine stone, stone pickaxe
//! and furnace, smelt. Usage: `cargo run --example survival_hands -- 127.0.0.1:25567 [name]`

use mc_bot::survival::act::error::{fail, Result};
use mc_bot::survival::act::ids::MENU_FURNACE;
use mc_bot::survival::act::smelt::Smelt;
use mc_bot::survival::act::Hands;
use mc_bot::world::BlockPos;
use std::time::Instant;

const P: &str = "oak_planks";
const C: &str = "cobblestone";
const S: &str = "stick";

fn inventory(h: &Hands) -> String {
    let stacks = h.inv.player.slots.iter().enumerate().filter_map(|(i, s)| s.map(|s| (i, s)));
    stacks.map(|(i, s)| format!("{i}:{}x{}(dmg {})", h.item_name(s.item), s.count, s.damage)).collect::<Vec<_>>().join(" ")
}

fn step<T: std::fmt::Debug>(h: &mut Hands, what: &str, f: impl FnOnce(&mut Hands) -> Result<T>) -> Result<T> {
    let start = Instant::now();
    let out = f(h);
    let secs = start.elapsed().as_secs_f32();
    match &out {
        Ok(v) => println!("OK   {what} -> {v:?} ({secs:.1} s, teleports {})", h.client.teleports),
        Err(e) => println!("FAIL {what}: {e} ({secs:.1} s)"),
    }
    println!("     feet {:?} inv: {}", h.client.feet, inventory(h));
    out
}

fn run(h: &mut Hands) -> Result<()> {
    if h.inv.player.slots.iter().any(|s| s.is_some()) {
        return fail("the test must start with an empty inventory");
    }
    step(h, "punch a tree (4 logs)", |h| h.gather(&["oak_log"], "oak_log", 4))?;
    step(h, "planks (2x2)", |h| h.craft_inventory(&[&["oak_log"]], P, 4))?;
    step(h, "sticks (2x2)", |h| h.craft_inventory(&[&[P], &[P]], S, 2))?;
    step(h, "crafting table (2x2)", |h| h.craft_inventory(&[&[P, P], &[P, P]], "crafting_table", 1))?;
    let table: BlockPos = step(h, "place the table", |h| h.place_nearby("crafting_table"))?;
    let wood: &[&[&str]] = &[&[P, P, P], &["", S, ""], &["", S, ""]];
    step(h, "wooden pickaxe (table)", |h| h.craft_table(table, wood, "wooden_pickaxe", 1))?;
    step(h, "mine stone (13 cobblestone)", |h| h.gather(&["stone"], C, 13))?;
    let stone: &[&[&str]] = &[&[C, C, C], &["", S, ""], &["", S, ""]];
    step(h, "stone pickaxe (table)", |h| h.craft_table(table, stone, "stone_pickaxe", 1))?;
    let ring: &[&[&str]] = &[&[C, C, C], &[C, "", C], &[C, C, C]];
    step(h, "furnace (table)", |h| h.craft_table(table, ring, "furnace", 1))?;
    let furnace = step(h, "place the furnace", |h| h.place_nearby("furnace"))?;
    let job = Smelt { input: C, count: 2, fuel: P, fuel_count: 2, output: "stone" };
    step(h, "smelt 2 cobblestone with planks", |h| h.smelt(furnace, job))?;
    step(h, "mine one stone with the stone pickaxe", |h| {
        let have = h.count_of(C);
        h.gather(&["stone"], C, have + 1)
    })?;
    // close range check that the furnace screen still opens
    step(h, "reopen the furnace", |h| {
        h.open_container(furnace, MENU_FURNACE)?;
        h.close_container()
    })?;
    println!("food {} health {}", h.vitals.food, h.vitals.health);
    Ok(())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:25567".into());
    let name = args.next().unwrap_or_else(|| "HandsBot".into());
    let eat = args.next().is_some_and(|a| a == "--eat");
    let Some((host, port)) = addr.rsplit_once(':').and_then(|(h, p)| Some((h, p.parse::<u16>().ok()?))) else {
        eprintln!("address must be host:port");
        std::process::exit(2);
    };
    let result = Hands::join(&addr, host, port, &name).and_then(|mut h| {
        h.idle(std::time::Duration::from_secs(3))?;
        println!("joined at {:?}, food {}, inv: {}", h.client.feet, h.vitals.food, inventory(&h));
        if eat {
            let food = h.vitals.food;
            let eaten = step(&mut h, "eat while hungry", |h| h.eat_if_hungry(18))?;
            println!("food {food} -> {}, ate {eaten}", h.vitals.food);
            return Ok(());
        }
        run(&mut h)
    });
    match result {
        Ok(()) => println!("RESULT: all steps passed"),
        Err(e) => {
            println!("RESULT: failed: {e}");
            std::process::exit(1);
        }
    }
}
