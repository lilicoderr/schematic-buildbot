//! `build-bot survival <schematic> <host:port> --then-build`: gather the build's whole material
//! list (scaffold included), bring it to the site and build. Both phases resume.

use super::plan_cmds::fail;
use super::survival_build_cmd::{build_phase, print_needs, print_shortfalls, read_resume, refuses_unseen};
use mc_bot::nav::Cell;
use mc_bot::schematic::Schematic;
use mc_bot::survival::build::needs::{needs, SCAFFOLD_ITEMS};
use mc_bot::survival::build::run::Config;
use mc_bot::survival::build::state;
use mc_bot::survival::combat::fighter::Fighter;
use mc_bot::survival::pipeline::{saved, Job, Provision};
use mc_bot::survival::run::{Body, Outcome, Run};
use mc_bot::{slice, tr};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Options {
    pub site: Option<Cell>,
    pub scaffold: Option<String>,
    pub build_state: Option<String>,
    pub break_unseen: bool,
}

/// `connect` joins the server; nothing connects before the blueprint is known to be buildable.
pub fn then_build(schem: &Schematic, gather_state: &Path, o: &Options, connect: impl FnOnce() -> Run<Fighter>) -> i32 {
    let version = mc_bot::version::DEFAULT;
    // the same input always gives the same plan, which is what resuming relies on
    let plan = slice::slice(schem, (0, 64, 0), version.protocol).unwrap_or_else(|e| fail(e));
    let known = |i: &str| version.tables.item_id(i).is_some();
    let wanted = needs(&plan, &known);
    print_needs(&wanted);
    if !wanted.unsupported.is_empty() {
        println!("{}", tr!("refused: survival cannot build this blueprint; nothing was gathered", "거절: 서바이벌에서 지을 수 없는 설계도입니다. 아무것도 모으지 않았습니다"));
        return 3;
    }
    for (p, n) in plan.header.unreachable.iter().take(10) {
        println!("{}", tr!("will not be built: {} at {} {} {}", "지을 수 없어 제외: {} ({} {} {})", n, p.x, p.y, p.z));
    }
    if let Some(s) = o.scaffold.as_deref().filter(|s| !SCAFFOLD_ITEMS.contains(s)) {
        fail(tr!("--scaffold must be dirt or cobblestone, got {}", "--scaffold 는 dirt 또는 cobblestone 입니다: {}", s));
    }
    let plan_id = state::fingerprint(&plan);
    let build_file = o.build_state.clone().map_or_else(|| gather_state.with_extension("build"), PathBuf::from);
    let job_file = gather_state.with_extension("pipeline");
    let building = read_resume(&build_file, plan_id, state::resume);
    let known_job = read_resume(&job_file, plan_id, saved::resume);
    if let Some(s) = &known_job {
        if o.site.is_some_and(|c| c != s.site) || o.scaffold.as_ref().is_some_and(|c| *c != s.scaffold) {
            fail(tr!(
                "{} already fixes the site {:?} and scaffold {}; delete it to choose again",
                "{} 에 건축 위치 {:?} 와 비계 {} 이(가) 정해져 있습니다. 바꾸려면 파일을 지우세요",
                job_file.display(), s.site, s.scaffold
            ));
        }
    }
    if refuses_unseen(&plan, building.map_or(0, |s| s.steps_done), o.break_unseen) {
        return 3;
    }
    let mut run = connect();
    let fresh = known_job.is_none();
    let chosen = known_job.unwrap_or_else(|| saved::Saved {
        site: o.site.unwrap_or_else(|| run.body.feet()),
        scaffold: o.scaffold.clone().unwrap_or_else(|| SCAFFOLD_ITEMS[0].into()),
    });
    let job = Job::new(&plan, chosen.site, &chosen.scaffold, &known).unwrap_or_else(|e| fail(e.join(", ")));
    let chests = if building.is_some() {
        println!("{}", tr!("a build is under way: resuming it", "건축 중인 상태입니다. 이어서 짓습니다"));
        run.site_chests(&job)
    } else {
        saved::save(&job_file, plan_id, &chosen).unwrap_or_else(|e| fail(format!("{}: {e}", job_file.display())));
        let (x, y, z) = chosen.site;
        println!("{}", tr!("phase 1: gathering; the build will start from {} {} {}", "1단계: 채집. 건축은 {} {} {} 에서 시작합니다", x, y, z));
        match run.provision(&job) {
            Provision::Ready { chests } => chests,
            Provision::Refused(why) => {
                if fresh {
                    let _ = std::fs::remove_file(&job_file);
                }
                println!("{}", tr!("refused: the bot cannot get these: {}", "거절: 봇이 구할 수 없는 재료입니다: {}", why.join(", ")));
                println!("{}", tr!("put them into its inventory and run again", "인벤토리에 넣어 주고 다시 실행하세요"));
                return 3;
            }
            Provision::Short(list) => {
                print_shortfalls(&list);
                return 2;
            }
            Provision::Stopped(outcome) => return stopped(&outcome),
        }
    };
    println!("{}", tr!("phase 2: building", "2단계: 건축"));
    let hands = &mut run.body.hands;
    // nobody reads the combat layer's packets any more
    hands.watch = &[];
    hands.watched.clear();
    let config = Config { chests, state_file: Some(build_file), break_unseen: o.break_unseen };
    let code = build_phase(hands, &plan, &config, Some(&chosen.scaffold), building);
    if code == 0 {
        // the build took from the chests by the site: what the gather state lists there is out
        // of date (a stopped build keeps the lists, which say which chests to resume from)
        let used: Vec<_> = config.chests.iter().map(|c| (c.x, c.y, c.z)).collect();
        run.state.chests.iter_mut().filter(|c| used.contains(&c.0)).for_each(|c| c.1.clear());
        run.state.save();
        let _ = std::fs::remove_file(&job_file);
    }
    code
}

fn stopped(outcome: &Outcome) -> i32 {
    match outcome {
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
        Outcome::Done => 0,
    }
}
