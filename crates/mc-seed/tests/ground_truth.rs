//! Answers recorded from a vanilla 1.21.1 server's `/locate` (tools/verify_seed.py).

use mc_seed::Structure::*;
use mc_seed::{Dimension, Structure, Version, World};

const V: Version = Version::V1_21_1;

type Located = (i64, Option<Structure>, (i32, i32), (i32, i32));

/// (seed, kind or stronghold, origin, position `/locate` printed)
#[rustfmt::skip]
const STRUCTURES: &[Located] = &[
    (12345, Some(Village), (825, -5834), (-896, -5712)),
    (12345, Some(Village), (-1108, 36), (-2096, 32)),
    (12345, Some(Village), (-2828, -1573), (-3504, -1456)),
    (12345, Some(RuinedPortal), (-1723, 3209), (-1664, 3376)),
    (12345, Some(RuinedPortal), (4276, -3144), (4128, -2880)),
    (12345, Some(RuinedPortal), (4023, 3063), (4000, 2704)),
    (12345, None, (2256, -3271), (2208, -3904)),
    (12345, None, (-3573, -2630), (-2864, -4928)),
    (12345, None, (5779, -4725), (7056, -4928)),
    (12345, Some(Fortress), (-1390, 591), (-1376, 624)),
    (12345, Some(Fortress), (1329, 201), (1472, 304)),
    (12345, Some(Fortress), (-1486, -1473), (-1520, -1392)),
    (12345, Some(Bastion), (1172, 197), (448, 16)),
    (12345, Some(Bastion), (-1067, 1291), (-1008, 1168)),
    (12345, Some(Bastion), (867, -756), (624, -1280)),
    (12345, Some(NetherRuinedPortal), (-1336, -549), (-1552, -640)),
    (12345, Some(NetherRuinedPortal), (-1010, 544), (-1184, 272)),
    (12345, Some(NetherRuinedPortal), (-614, 773), (-256, 656)),
    (-4172144997902289642, Some(Village), (-3778, 1996), (-3440, 1824)),
    (-4172144997902289642, Some(Village), (173, -2349), (720, -3568)),
    (-4172144997902289642, Some(Village), (-362, 5167), (-736, 4720)),
    (-4172144997902289642, Some(RuinedPortal), (5591, -3145), (5280, -3024)),
    (-4172144997902289642, Some(RuinedPortal), (-4215, 2977), (-4368, 2784)),
    (-4172144997902289642, Some(RuinedPortal), (-992, -86), (-1120, -336)),
    (-4172144997902289642, None, (-3965, -3274), (-3728, -3056)),
    (-4172144997902289642, None, (-2826, 931), (-4704, 1824)),
    (-4172144997902289642, None, (-5383, 2046), (-4704, 1824)),
    (-4172144997902289642, Some(Fortress), (1214, 856), (1136, 640)),
    (-4172144997902289642, Some(Fortress), (-383, 365), (-736, -240)),
    (-4172144997902289642, Some(Fortress), (-323, 1470), (-400, 1536)),
    (-4172144997902289642, Some(Bastion), (1057, 643), (576, 560)),
    (-4172144997902289642, Some(Bastion), (-139, 1455), (-640, 928)),
    (-4172144997902289642, Some(Bastion), (-132, 1465), (-640, 928)),
    (-4172144997902289642, Some(NetherRuinedPortal), (210, 129), (272, 64)),
    (-4172144997902289642, Some(NetherRuinedPortal), (-360, -1315), (-448, -1552)),
    (-4172144997902289642, Some(NetherRuinedPortal), (306, -1420), (224, -1872)),
];

/// (seed, in the nether, position `/locate biome` printed, biome)
#[rustfmt::skip]
const BIOMES: &[(i64, bool, [i32; 3], &str)] = &[
    (12345, false, [-2321, 64, -2276], "forest"),
    (12345, false, [-2008, 64, -180], "plains"),
    (12345, false, [-4556, 64, -3753], "desert"),
    (12345, false, [-100, 64, 1144], "taiga"),
    (12345, false, [-568, 64, -455], "jungle"),
    (12345, false, [-2259, 64, -1278], "swamp"),
    (12345, false, [-508, 64, -2479], "dark_forest"),
    (12345, false, [-2276, 64, -2214], "birch_forest"),
    (12345, true, [2830, 64, 646], "nether_wastes"),
    (12345, true, [-2357, 64, 179], "warped_forest"),
    (12345, true, [-1530, 64, -2905], "crimson_forest"),
    (12345, true, [3059, 64, -212], "soul_sand_valley"),
    (-4172144997902289642, false, [-924, 64, 73], "forest"),
    (-4172144997902289642, false, [-1770, 64, 1043], "plains"),
    (-4172144997902289642, false, [-1033, 64, 299], "desert"),
    (-4172144997902289642, false, [414, 64, -1602], "taiga"),
    (-4172144997902289642, false, [1633, 64, -696], "jungle"),
    (-4172144997902289642, false, [-529, 64, -588], "swamp"),
    (-4172144997902289642, false, [-1601, 64, -2174], "dark_forest"),
    (-4172144997902289642, false, [-2424, 64, -1506], "birch_forest"),
    (-4172144997902289642, true, [2360, 64, -706], "nether_wastes"),
    (-4172144997902289642, true, [-880, 64, 1484], "warped_forest"),
    (-4172144997902289642, true, [-1470, 64, 1410], "crimson_forest"),
    (-4172144997902289642, true, [2976, 64, -1699], "soul_sand_valley"),
];

#[test]
fn structures_match_vanilla_locate() {
    for &(seed, kind, origin, truth) in STRUCTURES {
        let dim = kind.map_or(Dimension::Overworld, Structure::dimension);
        let mut world = World::new(V, dim, seed).expect("world");
        let hits = match kind {
            Some(k) => world.nearest_structures(k, origin, 100_000, 40),
            None => world.nearest_strongholds(origin, 40),
        };
        assert!(hits.iter().any(|h| (h.x, h.z) == truth), "{seed} {kind:?} from {origin:?}: {truth:?}");
        assert!(hits.windows(2).all(|w| w[0].distance <= w[1].distance));
    }
}

#[test]
fn biomes_match_vanilla_locate() {
    for &(seed, nether, [x, y, z], name) in BIOMES {
        let dim = if nether { Dimension::Nether } else { Dimension::Overworld };
        let world = World::new(V, dim, seed).expect("world");
        let got = world.biome_at(x, y, z).and_then(|id| world.biome_name(id));
        assert_eq!(got, Some(name), "{seed} at {x} {y} {z}");
    }
}

#[test]
fn inputs_are_bounded() {
    let mut world = World::new(V, Dimension::Overworld, 1).expect("world");
    assert_eq!(world.biome_at(i32::MIN, 64, 0), None);
    assert_eq!(world.biome_at(0, i32::MAX, 0), None);
    assert!(world.nearest_structures(Fortress, (0, 0), 1000, 3).is_empty(), "wrong dimension");
    assert!(world.nearest_structures(Village, (0, 0), 1000, 0).is_empty());
    world.nearest_structures(Village, (i32::MAX, i32::MIN), 500, 2);
    assert_eq!(mc_seed::biome_name(V, -1), None);
    assert_eq!(mc_seed::biome_name(V, 100_000), None);
    assert_eq!(mc_seed::biome_id(V, "minecraft:no_such_biome"), None);
    assert!(mc_seed::biome_id(V, "minecraft:forest").is_some());
}
