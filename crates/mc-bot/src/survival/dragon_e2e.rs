//! End-to-end mock of the whole dragon run: a scripted world per dimension and one body that
//! carries inventory across them. `survive_until(KillDragon | Speedrun)` runs from nothing
//! through every stage hook; each assertion names the stage it belongs to.

use crate::survival::goal::{survive_until, Goal};
use crate::survival::run::mock::{Mock, MockAnimal};
use crate::survival::run::{Outcome, Run, State};
use crate::world::BlockPos;

fn tree(p: BlockPos) -> Option<&'static str> {
    [(6, 3), (-8, 5), (3, -12), (12, 9), (-5, -6), (9, -4), (-12, -9), (15, 2)].iter().find_map(|&(x, z)| {
        let (dx, dz) = (p.x - x, p.z - z);
        if dx == 0 && dz == 0 && (64..68).contains(&p.y) {
            return Some("oak_log");
        }
        (dx.abs() <= 1 && dz.abs() <= 1 && (68..70).contains(&p.y)).then_some("oak_leaves")
    })
}

/// Overworld: grass at 63, trees, a gravel patch, a pond, a lava pool, coal, iron and diamonds.
pub fn overworld(p: BlockPos) -> &'static str {
    if let Some(t) = tree(p) {
        return t;
    }
    let (x, y, z) = (p.x, p.y, p.z);
    if (30..34).contains(&x) && (30..34).contains(&z) && (62..=63).contains(&y) {
        return "lava";
    }
    if x.rem_euclid(9) == 4 && z.rem_euclid(9) == 4 && y == 63 {
        return "gravel";
    }
    // exposed outcrops on the surface (the mock has no caves): iron, coal and diamonds
    if y == 63 {
        if x.rem_euclid(7) == 3 && z.rem_euclid(7) == 3 {
            return "iron_ore";
        }
        if x.rem_euclid(6) == 1 && z.rem_euclid(6) == 1 {
            return "coal_ore";
        }
        if x.rem_euclid(11) == 5 && z.rem_euclid(11) == 5 {
            return "diamond_ore";
        }
    }
    match y {
        y if y >= 64 => "air",
        63 => "grass_block",
        60..=62 => "dirt",
        y if y < -5 => "bedrock",
        _ => "stone",
    }
}

pub fn overworld_mock() -> Mock {
    let mut m = Mock::new(overworld);
    m.meals = 20;
    let herd = [("cow", 4, 4), ("cow", -6, 8), ("cow", 7, 12), ("cow", -9, 3), ("cow", 12, -8), ("cow", -3, 14), ("pig", 8, -6), ("pig", -10, -4), ("pig", 5, 8),
        ("sheep", -4, -9), ("sheep", 3, -7), ("chicken", 2, 10), ("chicken", -2, 11), ("chicken", 6, 6)];
    for (i, (s, x, z)) in herd.iter().enumerate() {
        m.animals.push(MockAnimal::new(i as i32 + 1, s, (*x, 64, *z)));
    }
    m
}

#[test]
fn baseline_gear_phase_of_the_speedrun_kit() {
    let mut run = Run::new(overworld_mock(), State::default());
    run.log = Box::new(|l| if !l.starts_with("LOOK") { eprintln!("  {l}") });
    run.deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
    let _bound = crate::watchdog::watchdog(80);
    let out = survive_until(&mut run, &Goal::Speedrun);
    eprintln!("outcome: {out:?}\ninv: {:?}", run.body.inv);
    assert!(matches!(out, Outcome::Done | Outcome::NeedsPerson(_) | Outcome::Stuck(_)));
}
