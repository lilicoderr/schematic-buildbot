//! `build-bot survival <schematic> <host:port>`: gather and make a blueprint's materials
//! in survival, on foot. It stops with the materials carried or stored in chests.

use super::dig_scope::{area, dig_scope};
use super::plan_cmds::fail;
use super::survival_pipeline_cmd::{then_build, Options};
use std::path::Path;
use mc_bot::survival::combat::fighter::Fighter;
use mc_bot::survival::goal::{survive_until, Goal};
use mc_bot::survival::plan::{plan, wanted_for, Inventory};
use mc_bot::survival::run::ctx::Hint;
use mc_bot::survival::run::fight::CombatGuard;
use mc_bot::survival::run::protect::Area;
use mc_bot::survival::run::state::identity;
use mc_bot::survival::run::runner::{should_reconnect, MAX_RECONNECTS};
use mc_bot::survival::run::{Outcome, Run, State};
use mc_bot::{tr, version};
use mc_seed::{biome_id, Dimension, Version, World};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Wait before a resume joins again (the server may still be closing the old connection).
const RECONNECT_WAIT: Duration = Duration::from_secs(5);

struct Args {
    source: Option<String>,
    server: String,
    name: String,
    wanted: BTreeMap<String, u32>,
    /// `--goal`: run `survive_until` (gates and reserve on) instead of a bare wanted list.
    goal: Option<Goal>,
    state: Option<String>,
    minutes: Option<u64>,
    seed: Option<i64>,
    protected: Vec<Area>,
    gather_areas: Vec<Area>,
    anywhere: bool,
    /// `--xray`: ores count as targets without an open face (default off; see `Run::xray`).
    xray: bool,
    bed_strike: Option<bool>,
    /// What the state file is tied to.
    identity: String,
    then_build: bool,
    build: Options,
}

fn usage() -> String {
    tr!(
        "usage: build-bot survival <schematic> <host:port> [options]\n       build-bot survival --want iron_ingot=3 [--want ...] <host:port> [options]\n  --name NAME     bot name (default SurvivalBot)\n  --state FILE    resume file (default survival-NAME.state)\n  --minutes N     stop gathering (resumably) after N minutes (game time)\n  --tick-rate N   game ticks per second, 20 by default (the server: /tick rate N)\n  --gather-area x1,z1,x2,z2  dig only there (repeatable; this or the next is required)\n  --allow-gather-anywhere  dig wherever it walks; MAY DAMAGE BUILDS\n  --protect x1,z1,x2,z2  never dig or place there (repeatable)\n  --bed-strike    kill the perched dragon with beds (default on for a speedrun with 5 beds; --no-bed-strike)
  --seed N        your world's seed, used to head for a forest and to snap the stronghold estimate\n  --then-build    gather all the build needs (scaffold too), then build it; run again to resume\n    --site x,y,z  where the bot stands when building starts (default: where it first joins)\n    --scaffold dirt|cobblestone   --build-state FILE\n1.21.1 offline-mode servers only. Without --then-build the bot ends with the materials in its\ninventory or in chests it placed. --then-build is not live-verified. Only run it where you may dig.",
        "사용법: build-bot survival <설계도> <host:port> [옵션]\n       build-bot survival --want iron_ingot=3 [--want ...] <host:port> [옵션]\n  --name 이름     봇 이름 (기본 SurvivalBot)\n  --state 파일    이어하기 파일 (기본 survival-이름.state)\n  --minutes N     N분 뒤 채집 중단 (이어하기 가능, 게임 시간)\n  --tick-rate N   초당 게임 틱, 기본 20 (서버: /tick rate N)\n  --gather-area x1,z1,x2,z2  이 안에서만 팜 (반복 가능; 이것이나 다음 옵션이 필수)\n  --allow-gather-anywhere  다니는 곳 어디든 팜. 건축물이 손상될 수 있음\n  --protect x1,z1,x2,z2  이 영역은 파거나 놓지 않음 (반복 가능)\n  --bed-strike    앉은 용을 침대로 공격 (속도 달리기에 침대 5개 이상이면 기본 켜짐; --no-bed-strike)
  --seed N        내 월드의 시드. 숲 방향과 스트롱홀드 위치 보정에 씁니다 (선택)\n  --then-build    건축에 필요한 것(비계 포함)을 모두 모은 뒤 짓습니다. 다시 실행하면 이어합니다\n    --site x,y,z  건축을 시작할 때 봇이 설 자리 (기본: 처음 접속한 자리)\n    --scaffold dirt|cobblestone   --build-state 파일\n1.21.1 오프라인 모드 서버 전용. --then-build 가 없으면 재료는 인벤토리나 봇이 놓은 상자에\n남습니다. --then-build 는 실제 서버에서 아직 확인하지 않았습니다. 파도 되는 곳에서만 실행하세요."
    )
}

fn parse(args: &[String]) -> Args {
    let mut out = Args {
        source: None, server: String::new(), name: "SurvivalBot".into(),
        wanted: BTreeMap::new(), goal: None, state: None, minutes: None, seed: None, protected: Vec::new(),
        gather_areas: Vec::new(), anywhere: false, xray: false, bed_strike: None, identity: String::new(),
        then_build: false, build: Options { site: None, scaffold: None, build_state: None },
    };
    let mut positional = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().unwrap_or_else(|| fail(usage()));
        match a.as_str() {
            "-h" | "--help" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            "--name" => out.name = value(),
            "--state" => out.state = Some(value()),
            "--minutes" => out.minutes = Some(value().parse().unwrap_or_else(|_| fail(usage()))),
            "--tick-rate" => {
                let rate: u32 = value().parse().unwrap_or_else(|_| fail(usage()));
                mc_bot::tick::set_rate(rate).unwrap_or_else(|e| fail(e));
            }
            "--seed" => out.seed = Some(value().parse().unwrap_or_else(|_| fail(usage()))),
            "--protect" => out.protected.push(area(&value()).unwrap_or_else(|| fail(usage()))),
            "--gather-area" => out.gather_areas.push(area(&value()).unwrap_or_else(|| fail(usage()))),
            "--allow-gather-anywhere" => out.anywhere = true,
            "--xray" => out.xray = true,
            "--bed-strike" => out.bed_strike = Some(true),
            "--no-bed-strike" => out.bed_strike = Some(false),
            "--lang" => drop(value()),
            "--then-build" => out.then_build = true,
            "--site" => out.build.site = Some(cell(&value()).unwrap_or_else(|| fail(usage()))),
            "--scaffold" => out.build.scaffold = Some(value()),
            "--build-state" => out.build.build_state = Some(value()),
            "--goal" => {
                let name = value();
                out.goal = Some(Goal::parse(&name).unwrap_or_else(|| fail(tr!("--goal: iron, diamond, nether, dragon or speedrun, not {}", "--goal: iron, diamond, nether, dragon, speedrun 중 하나여야 합니다: {}", name))));
            }
            "--want" => {
                let pair = value();
                let (item, n) = pair.split_once('=').unwrap_or((&pair, "1"));
                let inv = Inventory::parse(&format!("{item} {n}"));
                let checked = inv.unwrap_or_else(|_| fail(tr!("--want: unknown {}", "--want: 알 수 없음 {}", pair)));
                let tools = checked.tools.into_iter().map(|t| (t.0, 1));
                for (item, n) in checked.items.into_iter().chain(tools) {
                    *out.wanted.entry(item).or_default() += n;
                }
            }
            s if s.starts_with("--") => fail(tr!("unknown option {}", "알 수 없는 옵션 {}", s)),
            _ => positional.push(a.clone()),
        }
    }
    out.server = positional.pop().unwrap_or_else(|| fail(usage()));
    out.source = positional.pop();
    if !positional.is_empty() || !sources_ok(out.source.is_some(), !out.wanted.is_empty(), out.goal.is_some()) {
        fail(usage());
    }
    // the build options mean nothing without a build, and a build needs a blueprint
    let b = &out.build;
    let build_options = b.site.is_some() || b.scaffold.is_some() || b.build_state.is_some();
    if (out.then_build && out.source.is_none()) || (!out.then_build && build_options) {
        fail(usage());
    }
    out
}

/// What to gather: a blueprint alone, or `--want` items and/or a `--goal` (a goal needs no wants).
fn sources_ok(blueprint: bool, wants: bool, goal: bool) -> bool {
    if blueprint {
        !wants && !goal
    } else {
        wants || goal
    }
}

/// "x,y,z"
fn cell(text: &str) -> Option<(i32, i32, i32)> {
    let n: Vec<i32> = text.split(',').map(|v| v.trim().parse()).collect::<Result<_, _>>().ok()?;
    match n[..] {
        [x, y, z] => Some((x, y, z)),
        _ => None,
    }
}

/// Join the server and set up the gather loop.
fn connect(a: &mut Args, state_file: &str, within: Option<Vec<Area>>) -> Run<Fighter> {
    try_connect(a, state_file, within).unwrap_or_else(|e| fail(tr!("cannot join: {}", "접속 실패: {}", e)))
}

/// [`connect`] that returns a failed join instead of ending the process (a resume retries it).
fn try_connect(a: &mut Args, state_file: &str, within: Option<Vec<Area>>) -> Result<Run<Fighter>, String> {
    let (host, port) = match a.server.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().unwrap_or_else(|_| fail(usage()))),
        None => (a.server.clone(), 25565),
    };
    let mut state = State::load(state_file.into()).unwrap_or_else(|e| fail(e.to_string()));
    if !state.bind(&a.identity) {
        fail(tr!(
            "{} belongs to another server or blueprint; use another --state file",
            "{} 은(는) 다른 서버나 설계도의 이어하기 파일입니다. 다른 --state 파일을 쓰세요",
            state_file
        ));
    }
    state.since = Some(Instant::now());
    let fighter = Fighter::join(&format!("{host}:{port}"), &host, port, &a.name).map_err(|e| e.to_string())?;
    let mut run = Run::new(fighter, state);
    run.guard = Box::new(mc_bot::survival::run::arbiter::Arbiter::new(CombatGuard::default()));
    // a resume joins again with the same areas: they are kept, not taken
    run.protected = a.protected.clone();
    run.within = within;
    run.wood_hint = a.seed.and_then(forest_hint);
    run.fortresses = a.seed.map(|s| mc_bot::survival::nether::fortress::from_seed("1.21.1", s, (0, 0), 4000, 6)).unwrap_or_default().into_iter().map(|t| (t.x, t.z)).collect();
    run.bed_strike = a.bed_strike;
    run.xray = a.xray;
    run.strongholds = a.seed.map(stronghold_positions).unwrap_or_default();
    let started = Instant::now();
    run.log = Box::new(move |line| {
        // the log clock is game time: at 40 ticks per second two game seconds pass per wall second
        let t = mc_bot::tick::game_secs(started.elapsed()) as u64;
        println!("[{:02}:{:02}] {line}", t / 60, t % 60);
    });
    // the budget counts the time of earlier sessions of this state file too
    let used = run.state.elapsed;
    // the budget is game time: at a higher tick rate the same game minutes take less wall time
    run.deadline = a.minutes.map(|m| {
        let game = (m * 60).saturating_sub(used) as f64;
        started + Duration::from_secs_f64(game * f64::from(mc_bot::tick::BASE_RATE) / f64::from(mc_bot::tick::rate()))
    });
    Ok(run)
}

/// The overworld's strongholds for this seed (empty if the world cannot be made).
fn stronghold_positions(seed: i64) -> Vec<(i32, i32)> {
    let Some(version) = Version::parse("1.21.1") else { return Vec::new() };
    let Some(mut world) = World::new(version, Dimension::Overworld, seed) else { return Vec::new() };
    world.nearest_strongholds((0, 0), 128).into_iter().map(|h| (h.x, h.z)).collect()
}

/// The nearest forest of the overworld for this seed.
fn forest_hint(seed: i64) -> Option<Hint> {
    let version = Version::parse("1.21.1")?;
    let world = World::new(version, Dimension::Overworld, seed)?;
    let woods = ["forest", "birch_forest", "flower_forest", "taiga", "dark_forest", "jungle"];
    let ids: Vec<i32> = woods.iter().filter_map(|n| biome_id(version, n)).collect();
    Some(Box::new(move |x, z| world.nearest_biome(&ids, (x, z), 1024).map(|hit| (hit.x, hit.z))))
}

pub fn survival_cmd(args: &[String]) {
    let mut a = parse(args);
    version::set_active(version::lookup("1.21.1").unwrap_or_else(|e| fail(e.to_string())));
    let within = dig_scope(std::mem::take(&mut a.gather_areas), a.anywhere);
    let path = a.state.clone().unwrap_or_else(|| format!("survival-{}.state", a.name));
    if let Some(source) = a.source.clone() {
        let schem = super::load_schematic(&source)
            .unwrap_or_else(|e| fail(tr!("failed to load blueprint ({}): {}", "설계도 불러오기 실패({}): {}", source, e)));
        a.wanted = wanted_for(&schem);
        a.identity = identity(&a.server, &a.wanted);
        if a.then_build {
            let build = std::mem::replace(&mut a.build, Options { site: None, scaffold: None, build_state: None });
            mc_bot::guard::lower_priority();
            let code = then_build(&schem, Path::new(&path), &build, || connect(&mut a, &path, within.clone()));
            std::process::exit(code);
        }
    }
    let extra = a.wanted.clone();
    if let Some(goal) = &a.goal {
        for (item, n) in goal.wanted() {
            a.wanted.entry(item).or_insert(n);
        }
    }
    a.identity = identity(&a.server, &a.wanted);
    let preview = plan(&a.wanted, &Inventory::default());
    println!("{}", tr!("{} tasks from an empty inventory", "빈 인벤토리 기준 작업 {}개", preview.tasks.len()));
    let goal = a.goal.take();
    let mut run = connect(&mut a, &path, within.clone());
    // a lost connection is resumed from the state file on a new join, MAX_RECONNECTS times at most
    let mut used = 0;
    let outcome = loop {
        let outcome = match &goal {
            // gates and the reserve are on; wants given too are gathered after the goal
            Some(goal) => match survive_until(&mut run, goal) {
                Outcome::Done if !extra.is_empty() => run.run(&extra),
                other => other,
            },
            None => run.run(&a.wanted),
        };
        let why = match &outcome {
            Outcome::Interrupted(why) if should_reconnect(why, used) => why.clone(),
            _ => break outcome,
        };
        // the next joins are tried until one gets in or the attempts are used up
        let mut next = None;
        while next.is_none() {
            used += 1;
            println!("{}", tr!("connection lost ({}): joining again from the state file ({} of {})", "연결 끊김({}): 이어하기 파일로 다시 접속합니다 ({}/{})", why, used, MAX_RECONNECTS));
            std::thread::sleep(RECONNECT_WAIT);
            match try_connect(&mut a, &path, within.clone()) {
                Ok(r) => next = Some(r),
                Err(e) if should_reconnect(&e, used) => println!("{}", tr!("cannot join: {}", "접속 실패: {}", e)),
                Err(e) => {
                    println!("{}", tr!("cannot join: {}", "접속 실패: {}", e));
                    break;
                }
            }
        }
        match next {
            Some(r) => run = r,
            None => break Outcome::Interrupted(why),
        }
    };
    let code = match outcome {
        Outcome::Done => {
            println!("{}", tr!("done: all materials are carried or stored", "완료: 모든 재료를 가졌거나 보관했습니다"));
            for (at, items) in &run.state.chests {
                println!("  chest {at:?}: {items:?}");
            }
            println!("  {}: {:?}", tr!("carried", "보유"), run.body.hands.inv_summary());
            0
        }
        Outcome::NeedsPerson(left) => {
            println!("{}", tr!("a person is needed for: {}", "사람이 필요합니다: {}", left.join(", ")));
            3
        }
        Outcome::Stuck(why) => {
            println!("{}", tr!("stuck: {}", "막힘: {}", why));
            4
        }
        Outcome::Interrupted(why) => {
            println!("{}", tr!("stopped ({}); run again to resume", "중단({}); 다시 실행하면 이어합니다", why));
            5
        }
        Outcome::NotImplemented(what) => {
            println!("{}", tr!("not implemented yet: {}", "아직 구현되지 않음: {}", what));
            6
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goal_alone_is_enough_and_a_blueprint_stands_alone() {
        assert!(sources_ok(false, false, true));
        assert!(sources_ok(false, true, false));
        assert!(sources_ok(false, true, true));
        assert!(sources_ok(true, false, false));
        assert!(!sources_ok(true, false, true) && !sources_ok(true, true, false));
        assert!(!sources_ok(false, false, false));
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn goal_option_is_parsed_and_want_stays_optional() {
        let a = parse(&args(&["--goal", "nether", "--gather-area", "0,0,9,9", "localhost:1"]));
        assert!(matches!(a.goal, Some(Goal::NetherReady)) && a.wanted.is_empty() && a.source.is_none());
        let b = parse(&args(&["--want", "iron_ingot=3", "localhost:1"]));
        assert!(b.goal.is_none() && b.wanted["iron_ingot"] == 3);
    }

    #[test]
    fn a_hook_goal_with_the_iron_set_plans_no_diamond_hunt_or_pickaxe() {
        use mc_bot::survival::goal::IRON_SET;
        let a = parse(&args(&["--goal", "nether-portal", "localhost:1"]));
        let goal = a.goal.expect("--goal nether-portal");
        let mut have = Inventory::default();
        for item in IRON_SET {
            have.add(item, 1, None);
        }
        let wanted = goal.wanted();
        assert!(!wanted.contains_key("diamond_pickaxe") && !wanted.contains_key("obsidian"), "{wanted:?}");
        let p = plan(&wanted, &have);
        let diamond: Vec<&str> = p.tasks.iter().map(|t| t.action.output().0).filter(|i| i.starts_with("diamond")).collect();
        assert!(diamond.is_empty(), "diamond still planned: {diamond:?}");
        for stage in goal.stages(&have, None) {
            assert!(!stage.contains_key("diamond_pickaxe"), "{stage:?}");
        }
    }
}

