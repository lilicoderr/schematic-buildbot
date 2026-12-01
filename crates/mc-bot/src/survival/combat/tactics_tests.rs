use super::grid::{Kind, TestGrid};
use super::mobs::{Hostile, PLAYER_TYPE};
use super::tactics::decide;
use super::threat::Strength;
use super::view::{Decision, Memory, View, Why};
use crate::world::Vec3;

const IRON: Strength = Strength { weapon_damage: 6.0, armor_points: 15, shield: true, health: 20.0, food: 20 };

fn mob(id: i32, type_id: i32, x: f64, z: f64) -> Hostile {
    Hostile::new(id, type_id, Vec3::new(x, 64.0, z)).unwrap()
}

fn view<'a>(grid: &'a TestGrid, mobs: &'a [Hostile], charged: bool) -> View<'a> {
    let feet = Vec3::new(0.5, 64.0, 0.5);
    let since_swing = if charged { 20 } else { 0 };
    View { grid, feet, mobs, bystanders: &[], projectiles: &[], me: IRON, since_swing, charge: 13, sweeping: true, has_food: true, blocks: 32, bow: Default::default(), wear: Default::default(), eating: 0 }
}

#[test]
fn a_player_is_never_targeted() {
    let g = TestGrid::flat(64);
    assert!(Hostile::new(9, PLAYER_TYPE, Vec3::new(2.0, 64.0, 0.5)).is_none());
    // a player stands where a mob would be hit: with a sword, nobody near them is swung at
    let mobs = [mob(1, 124, 2.8, 0.5)];
    let player = [Vec3::new(2.8, 64.0, 1.9)];
    let mut v = view(&g, &mobs, true);
    v.bystanders = &player;
    assert!(!matches!(decide(&v, &mut Memory::default()), Decision::Strike { .. }));
    v.bystanders = &[];
    assert!(matches!(decide(&v, &mut Memory::default()), Decision::Strike { id: 1, .. }));
    // and with nobody but players around there is nothing to fight
    assert_eq!(decide(&view(&g, &[], true), &mut Memory::default()), Decision::Done);
}

#[test]
fn nothing_is_struck_through_a_wall_or_before_the_charge() {
    let mut g = TestGrid::flat(64);
    g.fill((1, 64, -3), (1, 66, 3), Kind::Solid);
    let mobs = [mob(1, 124, 2.8, 0.5)];
    assert!(!matches!(decide(&view(&g, &mobs, true), &mut Memory::default()), Decision::Strike { .. }));
    let open = TestGrid::flat(64);
    assert!(!matches!(decide(&view(&open, &mobs, false), &mut Memory::default()), Decision::Strike { .. }));
}

#[test]
fn a_swelling_creeper_is_fled_and_outranks_everything() {
    let g = TestGrid::flat(64);
    let mut c = mob(1, 23, 3.0, 0.5);
    c.swelling = true;
    c.swell_ticks = 3;
    let mobs = [c, mob(2, 124, -2.0, 6.5)];
    match decide(&view(&g, &mobs, true), &mut Memory::default()) {
        Decision::Move { path, why: Why::Blast, sprint: true, .. } => {
            let end = *path.last().unwrap();
            assert!((f64::from(end.0) + 0.5 - 3.0).hypot(f64::from(end.2)) > 7.0, "{end:?} must lead away");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_creeper_is_hit_from_outside_its_range_with_a_sprint_then_left() {
    let g = TestGrid::flat(64);
    let mobs = [mob(1, 23, 3.75, 0.5)];
    let first = decide(&view(&g, &mobs, true), &mut Memory::default());
    assert!(matches!(first, Decision::Strike { sprint: true, .. }), "{first:?}");
    let after = decide(&view(&g, &mobs, false), &mut Memory::default());
    assert!(matches!(after, Decision::Move { why: Why::Kite, .. }), "{after:?}");
}

#[test]
fn a_distant_creeper_does_not_hide_the_zombies_already_on_the_bot() {
    let g = TestGrid::flat(64);
    let mobs = [mob(1, 23, -10.5, 0.5), mob(2, 124, 2.4, 0.5), mob(3, 124, 0.5, 2.4)];
    let mut v = view(&g, &mobs, false);
    v.has_food = false;
    match decide(&v, &mut Memory::default()) {
        Decision::Block { face, .. } => assert!((face.x + 10.5).abs() > 5.0, "faced the far creeper"),
        Decision::Move { why: Why::Kite | Why::TakeSpot, .. } => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_ring_closing_in_open_ground_is_left_not_waited_for() {
    let g = TestGrid::flat(64);
    let mobs = [mob(1, 124, 7.5, 0.5), mob(2, 124, -6.5, 0.5), mob(3, 124, 0.5, 7.5), mob(4, 124, 0.5, -6.5)];
    let mut v = view(&g, &mobs, true);
    v.me = Strength { weapon_damage: 5.0, armor_points: 0, ..IRON };
    match decide(&v, &mut Memory::default()) {
        Decision::Move { sprint: true, why: Why::Kite, path, .. } => assert!(path.len() > 3),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_wounded_zombie_in_reach_is_finished_first() {
    let g = TestGrid::flat(64);
    let mut hurt = mob(2, 124, 0.5, 3.0);
    hurt.health = 3.0;
    let mobs = [mob(1, 124, 2.4, 0.5), hurt];
    let d = decide(&view(&g, &mobs, true), &mut Memory::default());
    assert!(matches!(d, Decision::Strike { id: 2, .. }), "{d:?}");
}

#[test]
fn an_arrow_on_the_way_raises_the_shield_toward_the_shooter() {
    let g = TestGrid::flat(64);
    let mut s = mob(1, 91, 10.5, 0.5);
    s.drawing = true;
    // 10 blocks: 7 ticks of flight; the shield goes up as the draw ends, not before
    s.draw_ticks = 19;
    // a second archer aims too, so there is no walking out of it
    let mut t = mob(2, 91, 10.5, 2.5);
    t.drawing = true;
    t.draw_ticks = 19;
    let both = [s, t];
    match decide(&view(&g, &both, false), &mut Memory::default()) {
        Decision::Block { face, .. } => assert!((face.x - 10.5).abs() < 0.1),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_hopeless_fight_in_a_sealed_pocket_walls_in() {
    let mut g = TestGrid::flat(64);
    g.fill((-1, 64, -1), (9, 66, 1), Kind::Solid);
    g.fill((0, 64, 0), (9, 66, 0), Kind::Air);
    let mobs = [mob(1, 124, 6.5, 0.5), mob(2, 124, 7.5, 0.5)];
    let mut v = view(&g, &mobs, true);
    v.me.health = 4.0;
    v.has_food = false;
    assert_eq!(decide(&v, &mut Memory::default()), Decision::WallIn);
}

#[test]
fn the_shield_stays_down_while_the_arrow_is_far_off() {
    let g = TestGrid::flat(64);
    let mut s = mob(1, 91, 10.5, 0.5);
    s.drawing = true;
    s.draw_ticks = 2;
    let d = decide(&view(&g, std::slice::from_ref(&s), false), &mut Memory::default());
    assert!(!matches!(d, Decision::Block { .. }), "{d:?}");
}

/// Live trace: six zombies on a bot with no shield, the top-ranked mob a spider 2.5 blocks off;
/// the bot stood still looking at the spider while a zombie hit it from half a block.
#[test]
fn a_waiting_bot_faces_the_mob_that_touches_it() {
    let g = TestGrid::flat(64);
    let mobs = [mob(1, 100, 0.5, 2.5), mob(2, 124, 1.0, 0.5)];
    let mut v = view(&g, &mobs, false);
    v.me.shield = false;
    let d = decide(&v, &mut Memory::default());
    let face = match &d {
        Decision::Hold { face } | Decision::Block { face, .. } => *face,
        Decision::Move { face: Some(f), .. } => *f,
        other => panic!("{other:?}"),
    };
    // toward the zombie at x 1.0, not the spider at z 2.5
    assert!((face.x - 1.0).abs() < 0.3 && (face.z - 0.5).abs() < 0.3, "{face:?} from {d:?}");
}

fn eating_view<'a>(grid: &'a TestGrid, mobs: &'a [Hostile]) -> View<'a> {
    let mut v = view(grid, mobs, true);
    v.eating = 12;
    v
}

/// Mid-meal the threats are re-read every tick: an archer's sight, a zombie coming, a creeper's
/// fuse all let go of the food (nothing is consumed); a far mob does not.
#[test]
fn a_meal_is_let_go_of_when_a_threat_comes() {
    let g = TestGrid::flat(64);
    let go = |mobs: &[Hostile]| decide(&eating_view(&g, mobs), &mut Memory::default());
    assert_eq!(go(&[]), Decision::Eat);
    assert_eq!(go(&[mob(1, 91, 25.5, 0.5)]), Decision::Eat);
    assert_eq!(go(&[mob(1, 91, 12.5, 0.5)]), Decision::StopEat);
    assert_eq!(go(&[mob(1, 124, 5.5, 0.5)]), Decision::StopEat);
    assert_eq!(go(&[mob(1, 124, 12.5, 0.5)]), Decision::Eat);
    let mut fuse = mob(1, 23, 9.5, 0.5);
    fuse.swelling = true;
    assert_eq!(go(&[fuse]), Decision::StopEat);
    assert_eq!(go(&[mob(1, 23, 6.5, 0.5)]), Decision::StopEat);
}

/// A ghast's fireball flying at the bot on a flat floor: the shield goes up when there is one,
/// else the bot steps out of the line (travel in the Nether relies on both).
#[test]
fn a_fireball_is_blocked_with_a_shield_and_dodged_without() {
    use super::fireball::fireball_reaction;
    use super::projectile::{Kind as PKind, Projectile};
    let g = TestGrid::flat(64);
    let ball = [Projectile {
        id: 2,
        kind: PKind::Fireball,
        pos: Vec3::new(0.5, 65.0, 20.5),
        vel: Vec3::new(0.0, 0.0, -1.0),
    }];
    let mut v = view(&g, &[], false);
    assert_eq!(fireball_reaction(&v, &mut Memory::default()), None);
    v.projectiles = &ball;
    let with = fireball_reaction(&v, &mut Memory::default());
    assert!(matches!(with, Some(Decision::Block { .. })), "{with:?}");
    v.me.shield = false;
    let without = fireball_reaction(&v, &mut Memory::default());
    assert!(
        matches!(without, Some(Decision::Dodge { .. })),
        "{without:?}"
    );
    // a ball flying past the bot is none of its business
    let wide = [Projectile {
        vel: Vec3::new(1.0, 0.0, 0.0),
        pos: Vec3::new(-15.5, 65.0, 10.5),
        ..ball[0]
    }];
    let mut far = view(&g, &[], false);
    far.projectiles = &wide;
    assert_eq!(fireball_reaction(&far, &mut Memory::default()), None);
}

/// No shield and hurt: the one archer's sight is broken (a wall between) before any approach.
#[test]
fn hurt_without_a_shield_an_archer_is_out_of_sight_first() {
    let mut g = TestGrid::flat(64);
    // a short wall off the line from the archer to the bot: the bot is seen, a cell behind is not
    g.fill((5, 64, 0), (5, 66, 1), Kind::Solid);
    let mut s = mob(1, 91, 10.5, 4.5);
    s.drawing = true;
    s.draw_ticks = 12;
    let mut v = view(&g, std::slice::from_ref(&s), true);
    v.me.shield = false;
    // badly hurt: the retreat (flee) may take the bot out of sight instead; just not on the archer
    v.me.health = 6.0;
    match decide(&v, &mut Memory::default()) {
        Decision::Move { why: Why::Cover | Why::Flee, .. } => {}
        other => panic!("badly hurt: {other:?}"),
    }
    // a little hurt: no straight walk at the archer (a cover block or a cover cell first)
    v.me.health = 7.5;
    match decide(&v, &mut Memory::default()) {
        Decision::Move { why: Why::Approach, .. } => panic!("hurt bare: walks straight at the archer"),
        Decision::Strike { .. } => panic!("hurt bare: strikes into the arrows"),
        _ => {}
    }
    v.me.health = 18.0;
    let healthy = decide(&v, &mut Memory::default());
    assert!(!matches!(healthy, Decision::Move { why: Why::Cover, .. }), "healthy: {healthy:?}");
}
