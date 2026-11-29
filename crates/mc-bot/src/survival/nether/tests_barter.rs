use super::barter::*;
use crate::nav::Cell;
use crate::survival::run::body::Res;
use std::collections::BTreeMap;

fn piglin(id: i32, at: Cell) -> Piglin {
    Piglin { id, at, baby: false, angry: false }
}

#[derive(Default)]
struct Mock {
    feet: Cell,
    inv: BTreeMap<String, u32>,
    gold: bool,
    health: f32,
    scene: Scene,
    /// Trades (1-based) that give pearls, and how many.
    pearl_on: Vec<(u32, u32)>,
    trades: u32,
    placed: Vec<Cell>,
    retreated: bool,
    tossed: u32,
}

impl BarterBody for Mock {
    fn feet(&self) -> Cell { self.feet }
    fn health(&self) -> f32 { self.health }
    fn count(&self, i: &str) -> u32 { self.inv.get(i).copied().unwrap_or(0) }
    fn gold_armor_worn(&self) -> bool { self.gold }
    fn wear_gold(&mut self) -> Res<()> {
        self.gold = true;
        Ok(())
    }
    fn scene(&self) -> Scene { self.scene.clone() }
    fn approach(&mut self, at: Cell) -> Res<()> {
        self.feet = (at.0 - 2, at.1, at.2);
        Ok(())
    }
    fn toss_toward(&mut self, item: &str, _at: Cell) -> Res<()> {
        *self.inv.get_mut(item).unwrap() -= 1;
        self.tossed += 1;
        self.trades += 1;
        Ok(())
    }
    fn retreat(&mut self, _from: Cell) -> Res<()> {
        self.retreated = true;
        Ok(())
    }
    fn place(&mut self, _item: &str, at: Cell) -> Res<()> {
        self.placed.push(at);
        Ok(())
    }
    fn collect(&mut self, _items: &[&str], _r: f64) -> Res<()> { Ok(()) }
    fn rest(&mut self, _ms: u64) -> Res<()> {
        if let Some(&(_, n)) = self.pearl_on.iter().find(|p| p.0 == self.trades) {
            *self.inv.entry("ender_pearl".into()).or_default() += n;
        }
        Ok(())
    }
}

fn mock(ingots: u32) -> Mock {
    let mut m = Mock { gold: true, health: 20.0, feet: (0, 64, 0), ..Default::default() };
    m.inv.insert("gold_ingot".into(), ingots);
    m.scene.piglins.push(piglin(1, (6, 64, 0)));
    m
}

#[test]
fn odds_match_the_1_21_1_table() {
    // 10/459 per trade, 3 pearls on average: about 15 ingots a pearl, 184 for twelve
    assert!((pearls_per_trade() - 0.0654).abs() < 0.001);
    assert!((180..=190).contains(&ingots_expected(12)));
    assert!(ingots_budget(12) > ingots_expected(12));
    assert_eq!(ore_for_ingots(4), 9);
}

#[test]
fn trading_needs_gold_armor_calm_adults_and_no_brutes_or_hoglins() {
    let mut s = Scene::default();
    s.piglins.push(Piglin { baby: true, ..piglin(1, (2, 64, 0)) });
    assert_eq!(check(&s, (0, 64, 0), true, 20.0), Err(Refusal::NoPiglin));
    s.piglins.push(piglin(2, (4, 64, 0)));
    assert_eq!(check(&s, (0, 64, 0), false, 20.0), Err(Refusal::NoGoldArmor));
    assert_eq!(check(&s, (0, 64, 0), true, 5.0), Err(Refusal::Hurt));
    assert_eq!(check(&s, (0, 64, 0), true, 20.0), Ok(()));
    s.hoglins.push((8, 64, 0));
    assert_eq!(check(&s, (0, 64, 0), true, 20.0), Err(Refusal::Hoglin));
    s.hoglins.clear();
    s.brutes.push((20, 64, 0));
    assert_eq!(check(&s, (0, 64, 0), true, 20.0), Err(Refusal::Brute));
    s.brutes.clear();
    s.piglins[1].angry = true;
    assert_eq!(check(&s, (0, 64, 0), true, 20.0), Err(Refusal::AngryPiglin));
}

#[test]
fn the_nearest_calm_adult_is_picked_never_a_baby() {
    let mut s = Scene::default();
    s.piglins.push(Piglin { baby: true, ..piglin(1, (1, 64, 0)) });
    s.piglins.push(piglin(2, (9, 64, 0)));
    s.piglins.push(piglin(3, (5, 64, 0)));
    assert_eq!(pick(&s, (0, 64, 0)).unwrap().id, 3);
}

#[test]
fn the_booth_leaves_one_two_high_gap_and_a_roof() {
    let cells = booth_cells((0, 64, 0), (1, 0));
    assert!(!cells.contains(&(1, 64, 0)) && !cells.contains(&(1, 65, 0)));
    assert!(cells.contains(&(-1, 64, 0)) && cells.contains(&(0, 65, 1)) && cells.contains(&(0, 66, 0)));
    assert_eq!(cells.len(), 7);
    let mut m = mock(1);
    assert_eq!(build_booth(&mut m, "cobblestone", (1, 0)).unwrap(), 7);
}

#[test]
fn trades_one_ingot_at_a_time_until_the_pearls_are_in() {
    let mut m = mock(30);
    m.pearl_on = vec![(5, 2), (9, 3)];
    let r = run(&mut m, 4, 30).unwrap();
    assert_eq!(r, Report { ingots_spent: 9, pearls_gained: 5 });
    assert_eq!(m.count("gold_ingot"), 21);
}

#[test]
fn stops_at_the_ingot_budget_and_when_out_of_gold() {
    let mut m = mock(30);
    assert_eq!(run(&mut m, 12, 10).unwrap(), Report { ingots_spent: 10, pearls_gained: 0 });
    let mut m = mock(3);
    assert!(run(&mut m, 12, 50).is_err());
    assert_eq!(m.tossed, 3);
}

#[test]
fn puts_gold_armor_on_first_and_flees_a_brute() {
    let mut m = mock(5);
    m.gold = false;
    run(&mut m, 1, 1).unwrap();
    assert!(m.gold);
    let mut m = mock(5);
    m.scene.brutes.push((10, 64, 0));
    assert!(run(&mut m, 1, 5).is_err());
    assert!(m.retreated && m.tossed == 0);
}
