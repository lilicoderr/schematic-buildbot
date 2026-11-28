//! Options of `build-bot seed`.

use mc_bot::tr;
use mc_seed::{Dimension, Structure, Version};

pub const DEFAULT_WANTS: &str = "forest,village,ruined_portal,fortress";
/// Biomes with trees to cut, for `--want wood`.
const WOODED: [&str; 14] = [
    "forest", "flower_forest", "birch_forest", "old_growth_birch_forest", "dark_forest",
    "taiga", "snowy_taiga", "old_growth_pine_taiga", "old_growth_spruce_taiga", "jungle",
    "bamboo_jungle", "cherry_grove", "grove", "mangrove_swamp",
];

#[derive(Debug, PartialEq)]
pub enum Want {
    Biome { label: String, ids: Vec<i32>, dim: Dimension },
    Structure(Structure),
    Stronghold,
}

#[derive(Debug)]
pub struct SeedArgs {
    pub seed: i64,
    pub from: (i32, i32),
    pub version: Version,
    pub wants: Vec<(String, Want)>,
    pub radius: Option<i32>,
    pub count: usize,
}

pub fn parse_want(name: &str, version: Version) -> Option<Want> {
    let name = name.trim().to_ascii_lowercase();
    let structure = |s| Some(Want::Structure(s));
    match name.as_str() {
        "village" => structure(Structure::Village),
        "ruined_portal" => structure(Structure::RuinedPortal),
        "nether_ruined_portal" => structure(Structure::NetherRuinedPortal),
        "fortress" => structure(Structure::Fortress),
        "bastion" => structure(Structure::Bastion),
        "stronghold" => Some(Want::Stronghold),
        "wood" => {
            let ids = WOODED.iter().filter_map(|n| mc_seed::biome_id(version, n)).collect();
            Some(Want::Biome { label: name, ids, dim: Dimension::Overworld })
        }
        other => {
            let id = mc_seed::biome_id(version, other)?;
            let label = mc_seed::biome_name(version, id)?.to_string();
            let nether = ["nether_wastes", "soul_sand_valley", "crimson_forest", "warped_forest", "basalt_deltas"];
            // End biomes need another generator, which this tool does not set up
            if label.contains("end_") || label == "the_end" {
                return None;
            }
            let dim = if nether.contains(&label.as_str()) { Dimension::Nether } else { Dimension::Overworld };
            Some(Want::Biome { label, ids: vec![id], dim })
        }
    }
}

pub fn parse(args: &[String]) -> Result<SeedArgs, String> {
    let (mut seed, mut from, mut version) = (None, (0, 0), Version::V1_21_1);
    let (mut wants, mut radius, mut count) = (DEFAULT_WANTS.to_string(), None, 3usize);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| tr!("{} needs a value", "{} 옵션에 값이 필요합니다", a));
        let bad = |v: &str| tr!("invalid value for {}: {}", "{} 값이 잘못되었습니다: {}", a, v);
        match a.as_str() {
            "--from" => {
                let v = value()?;
                let n: Vec<i32> = v.split(',').map(|p| p.trim().parse()).collect::<Result<_, _>>().map_err(|_| bad(v))?;
                if n.len() != 2 || n.iter().any(|c| c.unsigned_abs() > 29_000_000) {
                    return Err(bad(v));
                }
                from = (n[0], n[1]);
            }
            "--version" => {
                let v = value()?;
                version = Version::parse(v).ok_or_else(|| tr!("unsupported version {} (1.20.4, 1.21.1, 1.21.4)", "지원하지 않는 버전 {} (1.20.4, 1.21.1, 1.21.4)", v))?;
            }
            "--want" => wants = value()?.clone(),
            "--radius" => {
                let v = value()?;
                radius = Some(v.parse().ok().filter(|r| (1..=mc_seed::MAX_RADIUS).contains(r)).ok_or_else(|| bad(v))?);
            }
            "--count" => {
                let v = value()?;
                count = v.parse().ok().filter(|c| (1..=50).contains(c)).ok_or_else(|| bad(v))?;
            }
            "--lang" => {
                value()?;
            }
            s if seed.is_none() && s.trim_matches(['[', ']']).parse::<i64>().is_ok() => {
                seed = s.trim_matches(['[', ']']).parse().ok();
            }
            s => return Err(tr!("unknown argument: {} (the seed is the number /seed prints)", "알 수 없는 인수: {} (시드는 /seed 가 출력하는 숫자입니다)", s)),
        }
    }
    let seed = seed.ok_or_else(|| tr!("seed needs the number that /seed prints on your server", "내 서버에서 /seed 가 출력하는 숫자가 필요합니다"))?;
    let wants = wants
        .split(',')
        .filter(|w| !w.trim().is_empty())
        .map(|w| parse_want(w, version).map(|p| (w.trim().to_ascii_lowercase(), p)).ok_or_else(|| tr!("unknown --want item: {}", "알 수 없는 --want 항목: {}", w)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SeedArgs { seed, from, version, wants, radius, count })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parses_seed_command() {
        let a = parse(&args("[-4172144997902289642] --from -10,20 --lang ko")).unwrap();
        assert_eq!((a.seed, a.from, a.version), (-4172144997902289642, (-10, 20), Version::V1_21_1));
        let names: Vec<&str> = a.wants.iter().map(|w| w.0.as_str()).collect();
        assert_eq!(names.join(","), DEFAULT_WANTS);
    }

    #[test]
    fn rejects_bad_input() {
        for bad in ["", "hello", "1 --from 3", "1 --from 99999999,0", "1 --want nope", "1 --version 9.9", "1 --count 0", "1 --radius -5", "1 2", "1 --from"] {
            assert!(parse(&args(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn wood_covers_several_biomes_and_nether_biomes_use_the_nether() {
        assert!(matches!(parse_want("wood", Version::V1_21_1), Some(Want::Biome { ids, .. }) if ids.len() > 8));
        assert!(matches!(parse_want("warped_forest", Version::V1_21_1), Some(Want::Biome { dim: Dimension::Nether, .. })));
    }
}
