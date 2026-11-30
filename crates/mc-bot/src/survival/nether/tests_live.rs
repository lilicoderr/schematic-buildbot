//! Manual live checks against a disposable test server; ignored by default and never run by CI.
//! Steps: docs/PROGRESS.md. `NETHER_PORT` is the port of a server on 127.0.0.1.

use super::frame::inspect;
use super::lava::{plan_cast, SPREAD_OVERWORLD};
use super::live::Traveller;
use super::memory::PortalMemory;
use super::{dimension::Dim, portal_build::find_site, run};
use crate::world::BlockPos;
use std::time::Duration;

fn join() -> Traveller {
    let port: u16 = std::env::var("NETHER_PORT").expect("set NETHER_PORT").parse().expect("a port number");
    let addr = format!("127.0.0.1:{port}");
    let mut t = Traveller::join(&addr, "127.0.0.1", port, "netherbot", PortalMemory::default()).expect("join");
    println!("joined in {:?}; give the items now (20 s)", t.dim);
    t.fighter.hands.idle(Duration::from_secs(20)).expect("idle");
    t.poll().expect("poll");
    t
}

/// Needs: obsidian 10, cobblestone 10, flint_and_steel; flat empty ground.
#[test]
#[ignore = "needs a live test server"]
fn nether_live_portal_and_back() {
    let mut t = join();
    assert_eq!(t.dim, Dim::Overworld);
    let site = find_site(&t.fighter.hands, t.fighter.hands.cell(), 16).expect("no clear site");
    println!("building at {site:?}");
    run::build_portal(&mut t.fighter.hands, &site, "cobblestone").expect("build");
    t.poll().expect("poll");
    assert!(inspect(&t.fighter.hands, &site).lit);
    assert_eq!(t.cross(site.at(1, 1, 0)).expect("enter"), Dim::Nether);
    println!("in the nether at {:?}; portals: {}", t.fighter.hands.cell(), t.memory.to_text());
    let back = t.fighter.hands.find_blocks(&["nether_portal"], 8, 1)[0];
    assert_eq!(t.cross(back).expect("return"), Dim::Overworld);
    println!("back at {:?}; portals: {}", t.fighter.hands.cell(), t.memory.to_text());
}

/// Needs: lava_bucket, water_bucket, cobblestone 8; flat solid ground at least 3 deep.
#[test]
#[ignore = "needs a live test server"]
fn nether_live_cast_one_obsidian() {
    let mut t = join();
    let (x, y, z) = t.fighter.hands.cell();
    let target = BlockPos::new(x, y - 1, z - 3);
    run::mine(&mut t.fighter.hands, target).expect("dig the pit");
    let plan = plan_cast(&t.fighter.hands, target).expect("plan");
    println!("{plan:?}");
    run::cast(&mut t.fighter.hands, &plan, "cobblestone", SPREAD_OVERWORLD).expect("cast");
    assert_eq!(t.fighter.hands.block_name(target), Some("obsidian"));
}
