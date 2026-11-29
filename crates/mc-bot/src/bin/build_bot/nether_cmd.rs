//! `build-bot nether ...`: offline plans (`--dry-run`, `hints`, `trip`) and, behind
//! `--live-untested`, the same actions against a server. The live paths were never run.

use super::dig_scope::{area, dig_scope};
use super::plan_cmds::fail;
use mc_bot::survival::combat::fighter::Fighter;
use mc_bot::survival::nether::{body::NetherBody, frame::Frame};
use mc_bot::survival::nether::{guarded::Watched, hints, live_guard::LiveHost, portal_build, report, run, run_frame, search};
use mc_bot::survival::nether::{refill::SourceBook, travel::no_guard};
use mc_bot::survival::plan::{self, Inventory};
use mc_bot::survival::run::protect::{Area, Rules};
use mc_bot::tr;
use mc_seed::Version;

fn usage() -> String {
    tr!(
        "build-bot nether portal --dry-run          build a portal from 10 carried obsidian (plan)\nbuild-bot nether cast --dry-run [--steps]  cast the frame in place, no diamond pickaxe (plan)\nbuild-bot nether trip <schematic> [--have inventory.txt]  what to gather in the Nether\nbuild-bot nether hints <seed> [--from x,z] [--count N]    ruined portals and fortresses (1.21.1; your own seed)\nbuild-bot nether portal|cast|search <host:port> --live-untested [--name N]\n  portal|cast need --gather-area x1,z1,x2,z2 (repeatable) or --allow-gather-anywhere\n  (may damage builds); --protect x1,z1,x2,z2 areas are never touched\n  the live commands have NEVER been run against a real server: use a throwaway one",
        "build-bot nether portal --dry-run          가진 흑요석 10개로 포탈 짓기 (계획)\nbuild-bot nether cast --dry-run [--steps]  다이아 곡괭이 없이 틀을 제자리 주조 (계획)\nbuild-bot nether trip <설계도> [--have 보유목록.txt]  네더에서 구할 것\nbuild-bot nether hints <시드> [--from x,z] [--count 개수]  폐허 포탈·요새 (1.21.1; 직접 입력한 시드)\nbuild-bot nether portal|cast|search <호스트:포트> --live-untested [--name 이름]\n  portal|cast 는 --gather-area x1,z1,x2,z2 (반복 가능)나 --allow-gather-anywhere\n  (건축물이 손상될 수 있음)가 필요합니다. --protect x1,z1,x2,z2 영역은 건드리지 않습니다\n  실서버 명령은 실제 서버에서 한 번도 실행한 적이 없습니다. 버려도 되는 서버에서만 쓰세요"
    )
}

#[derive(Default)]
struct Args {
    words: Vec<String>,
    dry_run: bool,
    steps: bool,
    live: bool,
    have: Option<String>,
    name: Option<String>,
    from: (i32, i32),
    count: Option<usize>,
    protected: Vec<Area>,
    gather_areas: Vec<Area>,
    anywhere: bool,
}

fn parse(args: &[String]) -> Option<Args> {
    let mut out = Args::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dry-run" => out.dry_run = true,
            "--steps" => out.steps = true,
            "--live-untested" => out.live = true,
            "--have" => out.have = Some(it.next()?.clone()),
            "--name" => out.name = Some(it.next()?.clone()),
            "--count" => out.count = Some(it.next()?.parse().ok()?),
            "--from" => {
                let (x, z) = it.next()?.split_once(',')?;
                out.from = (x.trim().parse().ok()?, z.trim().parse().ok()?);
            }
            "--protect" => out.protected.push(area(it.next()?)?),
            "--gather-area" => out.gather_areas.push(area(it.next()?)?),
            "--allow-gather-anywhere" => out.anywhere = true,
            "--lang" => drop(it.next()),
            s if s.starts_with("--") => return None,
            _ => out.words.push(a.clone()),
        }
    }
    Some(out)
}

fn trip(a: &Args) {
    let Some(source) = a.words.get(1) else { fail(usage()) };
    let schem = super::load_schematic(source).unwrap_or_else(|e| fail(e));
    let have = a.have.as_ref().map_or_else(Inventory::default, |path| {
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| fail(format!("{path}: {e}")));
        Inventory::parse(&text).unwrap_or_else(|(n, line)| fail(format!("{path}:{n}: {line}")))
    });
    print!("{}", report::trip_text(&plan::plan(&plan::wanted_for(&schem), &have), &have));
}

fn print_hints(a: &Args) {
    let Some(seed) = a.words.get(1).and_then(|s| s.parse::<i64>().ok()) else { fail(usage()) };
    let goals = [(hints::Goal::RuinedPortal, "ruined portal"), (hints::Goal::NetherRuinedPortal, "nether ruined portal"), (hints::Goal::Fortress, "fortress")];
    println!("{}", tr!("predictions from the seed (1.21.1); --from is in the structure's own dimension", "시드로 예측한 위치 (1.21.1). --from 은 해당 구조물 차원의 좌표입니다"));
    for (goal, label) in goals {
        for hit in hints::hints(Version::V1_21_1, seed, goal, a.from, 5000, a.count.unwrap_or(3)) {
            println!("{label}: x={} z={} ({})", hit.x, hit.z, hit.distance);
        }
    }
}

fn live(what: &str, a: &Args, within: Option<Vec<Area>>) -> Result<(), String> {
    let Some(target) = a.words.get(1) else { return Err(usage()) };
    let Some((host, port)) = target.rsplit_once(':') else { return Err(usage()) };
    let port: u16 = port.parse().map_err(|_| usage())?;
    let name = a.name.as_deref().unwrap_or("NetherBot");
    let io = |e: std::io::Error| e.to_string();
    let fighter = Fighter::join(target, host, port, name).map_err(io)?;
    let rules = Rules { areas: a.protected.clone(), within, ..Rules::default() };
    // every walk, dig and lava pour is watched: mobs, health, fire and lava
    let mut t = Watched { host: LiveHost::new(fighter), rules };
    let here = t.cell();
    // a site is only taken where building and digging are allowed
    let allowed = |f: &Frame| f.obsidian().into_iter().all(|p| t.rules.may_dig_in(p));
    match what {
        "portal" => {
            let site = portal_build::find_site(&t, here, 16).ok_or("no clear site")?;
            if !allowed(&site) {
                return Err(outside());
            }
            run::build_portal(&mut t, &site, "cobblestone").map_err(io)?;
        }
        "cast" => {
            let site = run_frame::find_cast_site(&t, here, 12).ok_or("no clear site")?;
            if !allowed(&site) {
                return Err(outside());
            }
            let plan = mc_bot::survival::nether::cast_frame::plan_frame_cast(&t, &site, here)?;
            let mut book = SourceBook::default();
            run_frame::cast_frame(&mut t, &site, &plan, "cobblestone", &mut book, &mut no_guard).map_err(io)?;
            run_frame::light_cast_frame(&mut t, &site).map_err(io)?;
        }
        _ => {
            let band = (here.1 - 24, here.1 + 24);
            for pool in search::lava_pools(&t, here, search::MAX_RADIUS, band, 4).iter().take(5) {
                println!("lava pool: {} sources at {:?}", pool.sources.len(), pool.sources[0]);
            }
            match search::find_fortress(&t, here, search::MAX_RADIUS, band) {
                Some(f) => println!("fortress: {:?} ({} blocks), spawner {:?}", f.nearest, f.blocks, f.spawner),
                None => println!("no fortress in the loaded blocks"),
            }
        }
    }
    Ok(())
}

fn outside() -> String {
    tr!(
        "the nearest clear site is not inside an allowed area; stand inside your --gather-area",
        "가장 가까운 빈터가 허용 영역 밖입니다. --gather-area 안에서 시작하세요"
    )
}

pub fn nether_cmd(args: &[String]) {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        return println!("{}", usage());
    }
    let Some(a) = parse(args) else { fail(usage()) };
    match a.words.first().map(String::as_str) {
        Some("portal") if a.dry_run => print!("{}", report::portal_text()),
        Some("cast") if a.dry_run => match report::cast_plan() {
            Ok(plan) => print!("{}", report::cast_text(&plan, a.steps)),
            Err(e) => fail(e),
        },
        Some("trip") => trip(&a),
        Some("hints") => print_hints(&a),
        Some(what @ ("portal" | "cast" | "search")) if a.live && !a.dry_run => {
            eprintln!("{}", tr!("warning: this has never been run against a real server", "주의: 실제 서버에서 실행된 적이 없는 기능입니다"));
            // searching digs and builds nothing
            let within = if what == "search" { None } else { dig_scope(a.gather_areas.clone(), a.anywhere) };
            if let Err(e) = live(what, &a, within) {
                fail(e);
            }
        }
        _ => fail(usage()),
    }
}
