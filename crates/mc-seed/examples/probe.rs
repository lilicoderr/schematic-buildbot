//! Verification helper: reads queries on stdin, prints predictions (see tools/verify_seed.py).
use mc_seed::{Dimension, Structure, Version, World};
use std::io::BufRead;

fn main() {
    let v = Version::V1_21_1;
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("stdin");
        let a: Vec<&str> = line.split_whitespace().collect();
        let n = |i: usize| a[i].parse::<i64>().expect("number");
        let (kind, seed) = (a[0], n(1));
        let dim = |d: &str| if d == "nether" { Dimension::Nether } else { Dimension::Overworld };
        let kinds = [("village", Structure::Village), ("ruined_portal", Structure::RuinedPortal),
            ("nether_ruined_portal", Structure::NetherRuinedPortal), ("fortress", Structure::Fortress),
            ("bastion", Structure::Bastion)];
        let out = if kind == "at" {
            let w = World::new(v, dim(a[2]), seed).expect("world");
            w.biome_at(n(3) as i32, n(4) as i32, n(5) as i32).and_then(|id| w.biome_name(id)).unwrap_or("?").to_string()
        } else if kind == "biome" {
            let w = World::new(v, dim(a[2]), seed).expect("world");
            let id = mc_seed::biome_id(v, a[5]).expect("biome");
            let hit = w.nearest_biome(&[id], (n(3) as i32, n(4) as i32), 6400);
            hit.map_or("none".into(), |h| format!("{} {}", h.x, h.z))
        } else {
            let (x, z) = (n(2) as i32, n(3) as i32);
            let count = n(4) as usize;
            let hits = if kind == "stronghold" {
                World::new(v, Dimension::Overworld, seed).expect("world").nearest_strongholds((x, z), count)
            } else {
                let s = kinds.iter().find(|k| k.0 == kind).expect("kind").1;
                World::new(v, s.dimension(), seed).expect("world").nearest_structures(s, (x, z), 100_000, count)
            };
            hits.iter().map(|h| format!("{},{}", h.x, h.z)).collect::<Vec<_>>().join(" ")
        };
        println!("{out}");
    }
}
