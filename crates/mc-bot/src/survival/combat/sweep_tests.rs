//! Stage 2 scenarios on Hard: gear without armour, hazards, waves and a friendly player.

use super::grid::{Kind, TestGrid};
use super::sim::Sim;
use super::sweep::{sweep, Tally};
use super::threat::Strength;
use crate::world::Vec3;

const Z: i32 = 124;
const SK: i32 = 91;
const CR: i32 = 23;
const SP: i32 = 100;

/// A stone sword and nothing else.
const BARE: Strength = Strength { weapon_damage: 5.0, armor_points: 0, shield: false, health: 20.0, food: 20 };
/// With a shield, still no armour.
const STONE: Strength = Strength { shield: true, ..BARE };
const IRON: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 };

type Mobs = &'static [(i32, f64, f64)];

fn hard(grid: TestGrid, me: Strength, mobs: Mobs) -> Sim {
    let mut s = Sim::new(grid, me, (0.5, 0.5), mobs);
    s.hard = true;
    s
}

fn on(name: &'static str, grid: fn() -> TestGrid, me: Strength, mobs: Mobs) -> Tally {
    sweep(name, move || hard(grid(), me, mobs))
}

fn flat() -> TestGrid {
    TestGrid::flat(64)
}

/// A night in the open: mobs on every side.
const NIGHT: Mobs = &[(Z, 10.5, 0.5), (Z, -9.5, 1.5), (Z, 0.5, 11.5), (Z, 1.5, -10.5), (SP, 8.5, 8.5), (SK, -11.5, -9.5)];

#[test]
fn sweep_night_surround_bare() {
    on("night surround bare", flat, BARE, NIGHT);
}

#[test]
fn sweep_night_surround_stone() {
    on("night surround stone+shield", flat, STONE, NIGHT);
}

#[test]
fn sweep_night_surround_iron() {
    on("night surround iron", flat, IRON, NIGHT);
}

#[test]
fn sweep_creepers_bare() {
    on("2 creepers bare", flat, BARE, &[(CR, 10.5, 0.5), (CR, -3.5, 11.5)]);
}

#[test]
fn sweep_skeletons_bare() {
    on("2 skeletons bare", flat, BARE, &[(SK, 13.5, 4.5), (SK, 12.5, -5.5)]);
}

/// Pools of lava level with the ground all around the start.
fn lava_field() -> TestGrid {
    let mut g = flat();
    for (x, z) in [(-6, -2), (3, 3), (-3, 5), (4, -6), (-8, -8), (7, 0)] {
        g.fill((x, 63, z), (x + 1, 63, z + 2), Kind::Hazard);
    }
    g
}

const FOUR: Mobs = &[(Z, 12.5, 6.5), (Z, 12.5, -8.5), (Z, -12.5, 2.5), (SP, 1.5, 13.5)];

#[test]
fn sweep_lava_field() {
    on("lava field stone", lava_field, STONE, FOUR);
}

/// A plateau: a twelve block drop a few steps east and south.
fn cliff() -> TestGrid {
    let mut g = flat();
    g.fill((3, 52, -30), (30, 63, 30), Kind::Air);
    g.fill((-30, 52, 6), (2, 63, 30), Kind::Air);
    g
}

#[test]
fn sweep_cliff() {
    on("cliff stone", cliff, STONE, &[(Z, -10.5, 0.5), (Z, -9.5, -5.5), (Z, -12.5, 3.5), (SP, -4.5, -12.5)]);
}

fn river() -> TestGrid {
    let mut g = flat();
    g.fill((4, 61, -30), (8, 63, 30), Kind::Water);
    g
}

#[test]
fn sweep_water() {
    on("river stone", river, STONE, &[(Z, -10.5, 0.5), (Z, -9.5, -6.5), (Z, -11.5, 6.5), (SK, -14.5, 1.5)]);
}

/// Rock overhead and around, with a passage one wide and two high running along x.
fn tunnel(east: i32) -> TestGrid {
    let mut g = flat();
    g.fill((-24, 64, -6), (24, 68, 6), Kind::Solid);
    g.fill((-22, 64, 0), (east, 65, 0), Kind::Air);
    g
}

#[test]
fn sweep_tunnel_with_no_exit() {
    on("closed tunnel stone", || tunnel(2), STONE, &[(Z, -9.5, 0.5), (Z, -11.5, 0.5), (Z, -13.5, 0.5), (Z, -15.5, 0.5), (Z, -17.5, 0.5)]);
}

#[test]
fn sweep_tunnel_hurt_with_no_exit() {
    let hurt = Strength { health: 9.0, ..BARE };
    sweep("closed tunnel bare hurt", move || hard(tunnel(2), hurt, &[(Z, -12.5, 0.5), (Z, -14.5, 0.5), (Z, -16.5, 0.5)]));
}

#[test]
fn sweep_tunnel_from_both_ends() {
    on("open tunnel both ends stone", || tunnel(22), STONE, &[(Z, -10.5, 0.5), (Z, -13.5, 0.5), (Z, 10.5, 0.5), (Z, 13.5, 0.5)]);
}

/// A dark cave opening west, mobs coming from the east.
fn cave_mouth() -> TestGrid {
    let mut g = flat();
    g.fill((-16, 64, -5), (-3, 68, 5), Kind::Solid);
    g.fill((-15, 64, -3), (-3, 66, 3), Kind::Air);
    g
}

#[test]
fn sweep_cave_mouth() {
    on("cave mouth bare", cave_mouth, BARE, &[(Z, 10.5, 0.5), (Z, 11.5, 4.5), (Z, 11.5, -4.5), (Z, 13.5, 1.5), (SK, 15.5, -2.5)]);
}

/// Three groups, half a minute apart, with only the slow healing between.
fn waves(me: Strength) -> impl Fn() -> Sim + Send {
    move || {
        let mut s = hard(flat(), me, &[(Z, 12.5, 0.5), (Z, 12.5, 5.5)]);
        s.wave(300, &[(Z, -12.5, 1.5), (SP, -11.5, -6.5), (CR, 2.5, 14.5)]);
        s.wave(600, &[(Z, 1.5, -13.5), (Z, 13.5, -3.5), (SK, -14.5, 6.5)]);
        s
    }
}

#[test]
fn sweep_waves_stone() {
    sweep("waves stone+shield", waves(STONE));
}

#[test]
fn sweep_waves_iron() {
    sweep("waves iron", waves(IRON));
}

fn with_player(name: &'static str, me: Strength, at: (f64, f64), mobs: Mobs) -> Tally {
    sweep(name, move || {
        let mut s = hard(flat(), me, mobs);
        s.players = vec![Vec3::new(at.0, 64.0, at.1)];
        s
    })
}

#[test]
fn sweep_player_behind_the_retreat() {
    with_player("player behind, bare", BARE, (-11.5, 0.5), &[(Z, 9.5, 0.5), (Z, 10.5, 4.5), (Z, 10.5, -4.5), (Z, 13.5, 1.5), (CR, 14.5, -1.5)]);
}

#[test]
fn sweep_player_beside_the_fight() {
    with_player("player beside, stone", STONE, (0.5, 3.5), &[(Z, 10.5, 0.5), (Z, 11.5, 4.5), (Z, 10.5, -4.5)]);
}
