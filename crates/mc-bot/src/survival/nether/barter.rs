//! Piglin bartering for ender pearls (1.21.1). Pure rules (odds, what is safe, which piglin,
//! the trading booth) plus an executor over [`BarterBody`]. Ids: piglin 78, piglin_brute 79,
//! hoglin 51, zoglin 123 (PrismarineJS minecraft-data entities.json, 1.20.5 paths used by 1.21.1).
//! Odds: wiki "Bartering" loot table (2-4 pearls, weight 10 of 459 before 1.21.6 added the dried
//! ghast). **Not live-tested.**

use crate::nav::Cell;
use crate::survival::run::body::{soft, Res};

pub const PIGLIN: i32 = 78;
pub const PIGLIN_BRUTE: i32 = 79;
pub const HOGLIN: i32 = 51;
pub const ZOGLIN: i32 = 123;

/// Pearl weight and total weight of the 1.21.1 barter table; pearls come 2 to 4 at a time.
pub const PEARL_WEIGHT: f64 = 10.0;
pub const TOTAL_WEIGHT: f64 = 459.0;
pub const PEARLS_AVG: f64 = 3.0;
/// A piglin examines the ingot 120 ticks, then throws; a little slack on top.
pub const BARTER_WAIT_MS: u64 = 6500;
/// Nether gold ore gives 2 to 6 nuggets (4 on average); 9 nuggets make an ingot.
pub const NUGGETS_PER_ORE: f64 = 4.0;
/// A piglin only notices an ingot this close; the toss lands about three blocks away.
pub const TOSS_RANGE: f64 = 3.5;
pub const HOGLIN_KEEP_AWAY: f64 = 10.0;
pub const BRUTE_KEEP_AWAY: f64 = 24.0;
pub const MIN_HEALTH: f32 = 12.0;

/// Pearls one trade gives on average.
pub fn pearls_per_trade() -> f64 {
    PEARL_WEIGHT / TOTAL_WEIGHT * PEARLS_AVG
}

/// Gold ingots to spend on average for `pearls` pearls (one ingot is one trade).
pub fn ingots_expected(pearls: u32) -> u32 {
    (f64::from(pearls) / pearls_per_trade()).ceil() as u32
}

/// Ingots to bring so a normal run of luck still reaches `pearls`: a third on top.
pub fn ingots_budget(pearls: u32) -> u32 {
    (f64::from(ingots_expected(pearls)) * 1.35).ceil() as u32
}

/// Nether gold ore blocks that make `ingots` ingots (no Fortune).
pub fn ore_for_ingots(ingots: u32) -> u32 {
    (f64::from(ingots) * 9.0 / NUGGETS_PER_ORE).ceil() as u32
}

#[derive(Debug, Clone, PartialEq)]
pub struct Piglin {
    pub id: i32,
    pub at: Cell,
    pub baby: bool,
    /// Turned on the bot (aggressive flag): never traded with, never fought.
    pub angry: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub piglins: Vec<Piglin>,
    pub brutes: Vec<Cell>,
    pub hoglins: Vec<Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NoGoldArmor,
    Brute,
    Hoglin,
    Hurt,
    AngryPiglin,
    NoPiglin,
}

pub fn gap(a: Cell, b: Cell) -> f64 {
    let d = |p: i32, q: i32| f64::from(p - q).powi(2);
    (d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)).sqrt()
}

/// Whether trading may go on right now.
pub fn check(scene: &Scene, feet: Cell, gold_armor: bool, health: f32) -> Result<(), Refusal> {
    if !gold_armor {
        return Err(Refusal::NoGoldArmor);
    }
    if scene.brutes.iter().any(|b| gap(*b, feet) < BRUTE_KEEP_AWAY) {
        return Err(Refusal::Brute);
    }
    if scene.hoglins.iter().any(|h| gap(*h, feet) < HOGLIN_KEEP_AWAY) {
        return Err(Refusal::Hoglin);
    }
    if scene.piglins.iter().any(|p| p.angry && gap(p.at, feet) < 16.0) {
        return Err(Refusal::AngryPiglin);
    }
    if health < MIN_HEALTH {
        return Err(Refusal::Hurt);
    }
    if !scene.piglins.iter().any(|p| !p.baby) {
        return Err(Refusal::NoPiglin);
    }
    Ok(())
}

/// The nearest grown, calm piglin (a baby takes the ingot and keeps it).
pub fn pick(scene: &Scene, feet: Cell) -> Option<&Piglin> {
    scene
        .piglins
        .iter()
        .filter(|p| !p.baby && !p.angry)
        .min_by(|a, b| gap(a.at, feet).total_cmp(&gap(b.at, feet)).then(a.id.cmp(&b.id)))
}

/// Blocks that close a standing cell in on every side but `open` (a unit horizontal step), foot
/// and head level plus the roof. The one-wide, two-high gap lets a piglin (0.6 wide) look in
/// and throw, but not a hoglin (1.4 wide) or anything bigger.
pub fn booth_cells(stand: Cell, open: (i32, i32)) -> Vec<Cell> {
    let mut out = Vec::new();
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        if (dx, dz) == open {
            continue;
        }
        out.push((stand.0 + dx, stand.1, stand.2 + dz));
        out.push((stand.0 + dx, stand.1 + 1, stand.2 + dz));
    }
    out.push((stand.0, stand.1 + 2, stand.2));
    out
}

/// What the trading loop needs from a player.
pub trait BarterBody {
    fn feet(&self) -> Cell;
    fn health(&self) -> f32;
    fn count(&self, item: &str) -> u32;
    fn gold_armor_worn(&self) -> bool;
    /// Put the carried golden armor on.
    fn wear_gold(&mut self) -> Res<()>;
    /// Piglins, brutes and hoglins in sight.
    fn scene(&self) -> Scene;
    /// Walk to within [`TOSS_RANGE`] of `at` (never a hit, never a chest).
    fn approach(&mut self, at: Cell) -> Res<()>;
    /// Look at `at` and drop one `item`.
    fn toss_toward(&mut self, item: &str, at: Cell) -> Res<()>;
    /// Walk away from `from`.
    fn retreat(&mut self, from: Cell) -> Res<()>;
    /// Put a block of `item` at `at` (the booth).
    fn place(&mut self, item: &str, at: Cell) -> Res<()>;
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()>;
    fn rest(&mut self, millis: u64) -> Res<()>;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub ingots_spent: u32,
    pub pearls_gained: u32,
}

const MAX_SKIPS: u32 = 8;

/// Close the booth around the cell the bot stands in; cells already solid are skipped by the
/// body failing softly, so only a total failure is an error.
pub fn build_booth<B: BarterBody>(body: &mut B, block: &str, open: (i32, i32)) -> Res<u32> {
    let stand = body.feet();
    let mut placed = 0;
    for c in booth_cells(stand, open) {
        if body.place(block, c).is_ok() {
            placed += 1;
        }
    }
    if placed == 0 { soft("no booth block could be placed") } else { Ok(placed) }
}

/// Trade one ingot at a time until `want` pearls were gained or `max_ingots` are spent.
pub fn run<B: BarterBody>(body: &mut B, want: u32, max_ingots: u32) -> Res<Report> {
    let mut rep = Report::default();
    let start = body.count("ender_pearl");
    let mut skips = 0;
    while rep.pearls_gained < want && rep.ingots_spent < max_ingots {
        if body.count("gold_ingot") == 0 {
            return soft("out of gold ingots");
        }
        if !body.gold_armor_worn() {
            body.wear_gold()?;
        }
        let scene = body.scene();
        let feet = body.feet();
        match check(&scene, feet, body.gold_armor_worn(), body.health()) {
            Ok(()) => {}
            Err(Refusal::Brute | Refusal::Hoglin) => {
                let danger = scene.brutes.iter().chain(scene.hoglins.iter()).copied().next().unwrap_or(feet);
                body.retreat(danger)?;
                return soft("a brute or hoglin is near: left the spot");
            }
            Err(Refusal::AngryPiglin) => return soft("a piglin is angry: not trading"),
            Err(r) => return soft(format!("cannot trade: {r:?}")),
        }
        let Some(p) = pick(&scene, feet).cloned() else { return soft("no calm adult piglin") };
        if gap(p.at, feet) > TOSS_RANGE {
            body.approach(p.at)?;
        }
        if body.toss_toward("gold_ingot", p.at).is_err() {
            skips += 1;
            if skips > MAX_SKIPS {
                return soft("the ingot could not be thrown");
            }
            continue;
        }
        rep.ingots_spent += 1;
        body.rest(BARTER_WAIT_MS)?;
        let _ = body.collect(&["ender_pearl"], 8.0);
        rep.pearls_gained = body.count("ender_pearl").saturating_sub(start);
    }
    Ok(rep)
}
