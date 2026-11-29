//! Where the survival and nether commands may dig. Nothing is the default: the user says.

use super::plan_cmds::fail;
use mc_bot::survival::run::protect::Area;
use mc_bot::tr;

/// "x1,z1,x2,z2"
pub fn area(text: &str) -> Option<Area> {
    let n: Vec<i32> = text.split(',').map(|v| v.trim().parse()).collect::<Result<_, _>>().ok()?;
    match n[..] {
        [x1, z1, x2, z2] => Some(Area::new((x1, z1), (x2, z2))),
        _ => None,
    }
}

/// What `--gather-area` and `--allow-gather-anywhere` allow (`None`: no limit). Exits unless
/// exactly one of the two was given.
pub fn dig_scope(areas: Vec<Area>, anywhere: bool) -> Option<Vec<Area>> {
    match (areas.is_empty(), anywhere) {
        (false, false) => Some(areas),
        (true, true) => {
            eprintln!("{}", tr!(
                "WARNING: --allow-gather-anywhere: the bot may dig anywhere it walks and MAY DAMAGE BUILDS. The checks that spot buildings are guesses. --protect areas are still left alone.",
                "경고: --allow-gather-anywhere: 봇이 다니는 곳 어디든 팔 수 있어 건축물이 손상될 수 있습니다. 건축물 판별은 추정일 뿐입니다. --protect 영역은 그대로 보호합니다."
            ));
            None
        }
        _ => fail(tr!(
            "refusing to dig: say where it is allowed with --gather-area x1,z1,x2,z2 (repeatable), or pass --allow-gather-anywhere (may damage builds); not both",
            "파지 않습니다: --gather-area x1,z1,x2,z2 (반복 가능)로 파도 되는 곳을 지정하거나 --allow-gather-anywhere (건축물이 손상될 수 있음)를 주세요. 둘을 함께 쓸 수는 없습니다"
        )),
    }
}
