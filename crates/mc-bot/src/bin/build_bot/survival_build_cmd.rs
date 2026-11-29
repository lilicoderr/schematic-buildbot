//! `build-bot survival-build <schematic> <host:port>`: build with items from the inventory and
//! supply chests (1.21.1). `--dry-run` only prints what it needs.

use super::plan_cmds::{fail, flag, positionals};
use mc_bot::plan::Plan;
use mc_bot::survival::act::Hands;
use mc_bot::survival::build::excursion::hidden_breaks;
use mc_bot::survival::build::needs::{needs, Needs, Shortfall};
use mc_bot::survival::build::prepare::{prepare, Prepared};
use mc_bot::survival::build::run::{run, Config, Report};
use mc_bot::survival::build::state;
use mc_bot::world::BlockPos;
use mc_bot::{slice, tr};
use std::path::Path;

const VALUED: [&str; 5] = ["--chest", "--scaffold", "--name", "--state", "--lang"];

fn usage() -> String {
    tr!(
        "usage: build-bot survival-build <schematic file or URL> <host:port> [--chest x,y,z ...] [--scaffold dirt|cobblestone] [--name Bot] [--state file] [--break-unseen-scaffold]\n       build-bot survival-build <schematic> --dry-run\n 1.21.1 only. The build starts where the bot stands, on flat clear ground. Run it again to resume.",
        "사용법: build-bot survival-build <설계도 파일 또는 URL> <호스트:포트> [--chest x,y,z ...] [--scaffold dirt|cobblestone] [--name 이름] [--state 파일] [--break-unseen-scaffold]\n      build-bot survival-build <설계도> --dry-run\n  1.21.1 전용. 평평하고 비어 있는 땅에서 봇이 선 자리부터 짓습니다. 다시 실행하면 이어서 짓습니다."
    )
}

fn cell(text: &str) -> BlockPos {
    let v: Vec<i32> = text.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    match v[..] {
        [x, y, z] => BlockPos::new(x, y, z),
        _ => fail(tr!("--chest needs x,y,z, got {}", "--chest 는 x,y,z 형식입니다: {}", text)),
    }
}

fn chests(args: &[String]) -> Vec<BlockPos> {
    let values = args.windows(2).filter(|w| w[0] == "--chest").map(|w| cell(&w[1]));
    values.collect()
}

pub(super) fn print_needs(n: &Needs) {
    println!("{}", tr!("blocks to bring:", "필요한 블록:"));
    for (item, count) in &n.blocks {
        println!("  {item} x{count}");
    }
    if n.scaffold_total == 0 {
        println!("{}", tr!("scaffold: none needed", "비계: 필요 없음"));
    } else {
        println!(
        "{}",
        tr!(
            "scaffold: {} placements, at most {} standing; bring {} dirt (or cobblestone and a pickaxe) in addition",
            "비계: 설치 {}회, 동시에 최대 {}개. 흙(또는 조약돌과 곡괭이) {}개를 추가로 준비하세요",
            n.scaffold_total, n.scaffold_peak, n.scaffold_required()
        )
    );
    }
    for s in &n.unsupported {
        println!("{}", tr!("not buildable in survival: {}", "서바이벌에서 지을 수 없음: {}", s));
    }
}

fn print_report(plan: &Plan, r: &Report) {
    println!(
        "{}",
        tr!(
            "steps {}/{}, blocks placed {}, scaffold placed {} and broken {}, chest trips {}",
            "단계 {}/{}, 설치 블록 {}, 비계 설치 {} / 철거 {}, 상자 왕복 {}",
            r.steps_done, plan.steps.len(), r.placed, r.scaffold_placed, r.scaffold_broken, r.chest_trips
        )
    );
    for (p, want, why) in r.wrong.iter().take(20) {
        println!("{}", tr!("wrong at {} {} {}: wanted {}, {}", "불일치 {} {} {}: 원하는 값 {}, {}", p.x, p.y, p.z, want, why));
    }
    println!(
        "{}",
        tr!("wrong or missing blocks: {}, scaffold left standing: {}", "틀렸거나 없는 블록: {}, 남은 비계: {}", r.wrong.len(), r.leftover.len())
    );
    for p in r.leftover.iter().take(20) {
        println!("  scaffold {} {} {}", p.x, p.y, p.z);
    }
}

pub fn survival_build_cmd(args: &[String]) {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        return println!("{}", usage());
    }
    let positional = positionals(args, &VALUED, &["--dry-run", UNSEEN_FLAG]).unwrap_or_else(|e| fail(e));
    let dry = args.iter().any(|a| a == "--dry-run");
    let Some(source) = positional.first() else { fail(usage()) };
    let schem = super::load_schematic(source)
        .unwrap_or_else(|e| fail(tr!("failed to load blueprint ({}): {}", "설계도 불러오기 실패({}): {}", source, e)));
    let version = mc_bot::version::DEFAULT;
    mc_bot::version::set_active(version);
    mc_bot::guard::lower_priority();
    // the same input always gives the same plan, which is what resuming relies on
    let plan = slice::slice(&schem, (0, 64, 0), version.protocol).unwrap_or_else(|e| fail(e));
    let wanted = needs(&plan, &|i| version.tables.item_id(i).is_some());
    print_needs(&wanted);
    for (p, n) in plan.header.unreachable.iter().take(10) {
        println!("{}", tr!("will not be built: {} at {} {} {}", "지을 수 없어 제외: {} ({} {} {})", n, p.x, p.y, p.z));
    }
    if dry {
        return;
    }
    let Some(addr) = positional.get(1) else { fail(usage()) };
    let Some((host, port)) = addr.rsplit_once(':').and_then(|(h, p)| Some((h, p.parse::<u16>().ok()?))) else { fail(usage()) };
    let name = flag(args, "--name").unwrap_or_else(|| "BuildBot".into());
    let file = flag(args, "--state").unwrap_or_else(|| format!("{}.survival-state", schem.name.replace(|c: char| !c.is_alphanumeric(), "_")));
    let file = std::path::PathBuf::from(file);
    let saved = read_resume(&file, state::fingerprint(&plan), state::resume);
    let break_unseen = args.iter().any(|a| a == UNSEEN_FLAG);
    if refuses_unseen(&plan, saved.map_or(0, |s| s.steps_done), break_unseen) {
        std::process::exit(3);
    }
    let config = Config { chests: chests(args), state_file: Some(file), break_unseen };
    let forced = flag(args, "--scaffold");

    let mut hands = Hands::join(addr, host, port, &name).unwrap_or_else(|e| fail(e.to_string()));
    let code = build_phase(&mut hands, &plan, &config, forced.as_deref(), saved);
    if code != 0 {
        std::process::exit(code);
    }
}

pub(super) const UNSEEN_FLAG: &str = "--break-unseen-scaffold";

/// Whether the plan has scaffold, from step `from` on, that the sight rule would stop at, and
/// the user has not allowed breaking it by reach. Said before anything is gathered or placed.
pub(super) fn refuses_unseen(plan: &Plan, from: usize, allowed: bool) -> bool {
    let hidden: Vec<_> = hidden_breaks(plan).into_iter().filter(|h| h.0 >= from).collect();
    let Some(&(first, _)) = hidden.first() else { return false };
    println!(
        "{}",
        tr!(
            "{} scaffold block(s) of this plan cannot be seen from anywhere the bot can stand (first at step {}). Add {} to break those by reach alone",
            "이 계획의 비계 {}개는 봇이 설 수 있는 어느 자리에서도 보이지 않습니다 (처음은 {}단계). {} 를 붙이면 닿는 거리만으로 부숩니다",
            hidden.len(), first + 1, UNSEEN_FLAG
        )
    );
    !allowed
}

/// A resume file's contents (`None`: no file). A file of another plan ends the program.
pub(super) fn read_resume<T>(file: &Path, plan_id: u64, parse: fn(Option<&str>, u64) -> Result<Option<T>, &'static str>) -> Option<T> {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => fail(format!("{}: {e}", file.display())),
    };
    parse(text.as_deref(), plan_id).unwrap_or_else(|why| {
        fail(tr!(
            "not touching the resume file {}: {}. Delete it to start over, or pass another state file",
            "이어짓기 파일 {} 을(를) 건드리지 않습니다: {}. 처음부터 하려면 지우거나 다른 상태 파일을 지정하세요",
            file.display(), why
        ))
    })
}

pub(super) fn print_shortfalls(list: &[Shortfall]) {
    println!("{}", tr!("missing materials (nothing was placed):", "재료 부족 (아무것도 설치하지 않았습니다):"));
    for s in list {
        println!("  {}: need {}, have {}, short {}", s.item, s.need, s.have, s.need.saturating_sub(s.have));
    }
}

/// Check, build (or resume) and report with the bot already in the world. Returns the exit
/// code; the resume file is removed once the build has run to its end.
pub(super) fn build_phase(hands: &mut Hands, plan: &Plan, config: &Config, forced: Option<&str>, saved: Option<state::Saved>) -> i32 {
    let error = |e: std::io::Error| -> ! { fail(e.to_string()) };
    hands.idle(std::time::Duration::from_secs(3)).unwrap_or_else(|e| error(e));
    let ready = match prepare(hands, plan, &config.chests, forced, saved).unwrap_or_else(|e| error(e)) {
        Prepared::Ready(r) => r,
        Prepared::Short(list) => {
            print_shortfalls(&list);
            return 2;
        }
    };
    let o = plan.header.origin;
    let at = ready.off.pos(BlockPos::new(o.0, o.1, o.2));
    println!("{}", tr!("building at {} {} {} (from step {}, scaffold {})", "{} {} {} 에 건축 ({}단계부터, 비계 {})", at.x, at.y, at.z, ready.from + 1, ready.scaffold));
    let started = std::time::Instant::now();
    let report = run(hands, plan, &ready, config, &mut |m| println!("{m}")).unwrap_or_else(|e| error(e));
    print_report(plan, &report);
    println!("{}", tr!("elapsed {} s", "소요 {} 초", started.elapsed().as_secs()));
    if let Some(why) = &report.stopped {
        println!("{}", tr!("stopped: {} (run the same command to resume)", "중단: {} (같은 명령으로 이어서 실행)", why));
        return 1;
    }
    if let Some(file) = &config.state_file {
        let _ = std::fs::remove_file(file);
    }
    i32::from(!report.wrong.is_empty() || !report.leftover.is_empty())
}
