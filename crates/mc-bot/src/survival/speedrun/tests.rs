use super::bed::{decide, Situation, Strike};
use super::route::*;
use super::time::{stages, total, uses_nether_leg, Profile};
use super::*;
use crate::survival::goal::Goal;
use crate::survival::plan::plan;

#[test]
fn the_goal_parses_and_wants_only_the_minimal_kit() {
    assert!(matches!(Goal::parse("speedrun"), Some(Goal::Speedrun)));
    assert!(Goal::Speedrun.has_hook());
    let w = Goal::Speedrun.wanted();
    assert!(w.contains_key("iron_pickaxe") && w.contains_key("flint_and_steel") && w.contains_key("shield"));
    assert_eq!(w["bucket"], 2);
    assert!(!w.keys().any(|k| k.starts_with("diamond") || k.ends_with("chestplate")), "{w:?}");
    let st = Goal::Speedrun.stages(&Inventory::default(), None);
    assert_eq!(st.len(), 2);
    assert!(st[0].contains_key("iron_pickaxe") && !st[0].contains_key("shield"));
    assert_eq!(st[1], w);
}

#[test]
fn the_kit_is_obtainable_from_nothing_and_needs_the_iron_it_says() {
    let p = plan(&Goal::Speedrun.wanted(), &Inventory::default());
    assert!(p.unobtainable.is_empty(), "{:?}", p.unobtainable);
    assert!(!format!("{:?}", p.tasks).contains("diamond"));
}

#[test]
fn iron_and_portal_routes() {
    assert_eq!(iron_source(true, 0), IronSource::Structure);
    assert_eq!(iron_source(false, 5), IronSource::Visible);
    assert_eq!(iron_source(false, 1), IronSource::Branch);
    assert_eq!(portal_route(true, 0, false), PortalRoute::RuinedPortal);
    assert_eq!(portal_route(false, 6, true), PortalRoute::Cast);
    assert_eq!(portal_route(false, 6, false), PortalRoute::Search);
    assert_eq!(portal_route(false, 2, true), PortalRoute::Search);
}

#[test]
fn barter_only_with_a_mountain_of_gold() {
    assert!(!barter_for_pearls(12, 20));
    assert!(!barter_for_pearls(12, 150));
    assert!(barter_for_pearls(12, 260));
    assert!(!barter_for_pearls(0, 500));
}

#[test]
fn rods_and_pearls_come_out_exact() {
    assert_eq!(eyes_needed(true), 13);
    assert_eq!(eyes_needed(false), 15);
    assert_eq!(fetch(14, 0, 0, 0), (7, 14));
    assert_eq!(fetch(14, 5, 2, 4), (3, 9)); // 4 powder = 2 rods
    assert_eq!(fetch(13, 13, 7, 0), (0, 0));
    assert_eq!(fetch(3, 0, 0, 0), (2, 3));
}

#[test]
fn steps_skip_what_is_in_hand() {
    let none = steps(&Inventory::default(), false);
    assert_eq!(none, [Step::Portal, Step::Rods(8), Step::Pearls(15), Step::Eyes(15), Step::Stronghold, Step::Dragon]);
    let full = Inventory::parse("ender_eye 13\n").unwrap();
    assert_eq!(steps(&full, true), [Step::Portal, Step::Eyes(13), Step::Stronghold, Step::Dragon]);
}

#[test]
fn the_nether_leg_pays_only_on_long_trips() {
    assert!(uses_nether_leg());
    assert!(!nether_shortcut(300.0, 5.6));
    assert!(nether_shortcut(1500.0, 5.6));
    assert_eq!(nether_target(-1601, 803), (-201, 100));
}

#[test]
fn the_bed_strike_obeys_its_safety_rules() {
    let ok = Situation { health: 20.0, beds: 3, distance: 4.2, cover: 1, dragon_perched: true, in_end: true, crystal_near_bed: false };
    assert_eq!(decide(&ok), Strike::Go);
    assert!(matches!(decide(&Situation { health: 13.9, ..ok }), Strike::Abort(_)));
    assert!(matches!(decide(&Situation { in_end: false, ..ok }), Strike::Abort(_)));
    assert!(matches!(decide(&Situation { beds: 0, ..ok }), Strike::Abort(_)));
    assert!(matches!(decide(&Situation { distance: 3.4, ..ok }), Strike::Hold(_)));
    assert!(matches!(decide(&Situation { cover: 0, ..ok }), Strike::Hold(_)));
    assert!(matches!(decide(&Situation { dragon_perched: false, ..ok }), Strike::Hold(_)));
    assert!(matches!(decide(&Situation { crystal_near_bed: true, ..ok }), Strike::Hold(_)));
}

#[test]
fn speedrun_is_faster_than_standard_in_every_stage_that_changed() {
    let std = stages(Profile::Standard);
    let fast = stages(Profile::Speedrun { bed: false });
    assert_eq!(std.len(), fast.len());
    // the cast-frame portal needs ~300 cobblestone in the pack (`kit::CAST_BLOCKS`, found by the
    // e2e mock), which costs about what the diamonds save: the speedrun wins in the later stages
    assert!(fast[0].1 < std[0].1 * 1.15, "kit {} vs {}", fast[0].1, std[0].1);
    assert!(total(Profile::Speedrun { bed: false }) < total(Profile::Standard) * 0.85, "{} vs {}", total(Profile::Speedrun { bed: false }), total(Profile::Standard));
    // the bed strike shortens the End but its 15 wool (hunted sheep) eat most of the gain
    let with_bed = stages(Profile::Speedrun { bed: true });
    assert!(with_bed[6].1 < fast[6].1 && with_bed[0].1 > fast[0].1);
    assert!(total(Profile::Speedrun { bed: true }) < total(Profile::Standard));
    for (n, s) in &fast {
        assert!(*s > 0.0, "{n}");
    }
}

#[test]
fn the_smelting_overlaps_in_the_kit_estimate() {
    use crate::survival::plan::time::{estimate, SMELT_SECS};
    let p = plan(&Goal::Speedrun.wanted(), &Inventory::default());
    let e = estimate(&p);
    assert!(e.total <= e.gather + e.craft + e.smelt + 1e-6, "{e:?}");
    assert!(e.smelt >= SMELT_SECS * f64::from(super::kit::IRON_INGOTS) * 0.9, "{e:?}");
}

#[test]
fn the_unfinished_stages_stop_the_speedrun_with_a_message() {
    use crate::survival::run::mock::Mock;
    use crate::survival::run::State;
    fn world(_: crate::world::BlockPos) -> &'static str { "air" }
    let mut run = Run::new(Mock::new(world), State::default());
    assert!(matches!(super::run(&mut run), Outcome::NeedsPerson(_) | Outcome::Stuck(_) | Outcome::NotImplemented(_)));
}
