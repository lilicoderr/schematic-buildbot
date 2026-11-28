//! `build-bot survival-plan <schematic> [--have file]`: what to gather and make. Offline.

use super::plan_cmds::fail;
use mc_bot::survival::plan::{self, report, Inventory};
use mc_bot::tr;

pub fn survival_plan_cmd(args: &[String]) {
    let usage = || {
        tr!(
            "usage: build-bot survival-plan <schematic file or URL> [--have inventory.txt] [--lang en|ko]\n  inventory.txt: one `item count` per line; a worn tool: `iron_pickaxe 1 @120`\n  recipes and drops are those of 1.21.1; nothing connects to a server",
            "사용법: build-bot survival-plan <설계도 파일 또는 URL> [--have 보유목록.txt] [--lang en|ko]\n  보유목록.txt: 한 줄에 `아이템 개수`. 닳은 도구는 `iron_pickaxe 1 @120`\n  제작법·드롭은 1.21.1 기준이며 서버에 접속하지 않습니다"
        )
    };
    let (mut source, mut have_path) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return println!("{}", usage()),
            "--have" => have_path = Some(it.next().unwrap_or_else(|| fail(usage()))),
            "--lang" => drop(it.next()),
            s if s.starts_with("--") => fail(tr!("unknown option {}", "알 수 없는 옵션 {}", s)),
            _ if source.is_none() => source = Some(a),
            _ => fail(usage()),
        }
    }
    let Some(source) = source else { fail(usage()) };
    let schem = super::load_schematic(source)
        .unwrap_or_else(|e| fail(tr!("failed to load blueprint ({}): {}", "설계도 불러오기 실패({}): {}", source, e)));
    let have = match have_path {
        None => Inventory::default(),
        Some(path) => {
            let text = std::fs::read_to_string(path).unwrap_or_else(|e| fail(format!("{path}: {e}")));
            Inventory::parse(&text).unwrap_or_else(|(n, line)| {
                fail(tr!("{} line {}: cannot read `{}`", "{} {}번째 줄: `{}` 을(를) 읽을 수 없습니다", path, n, line))
            })
        }
    };
    let wanted = plan::wanted_for(&schem);
    println!(
        "{}",
        tr!(
            "survival plan for '{}': {} blocks, {} kinds of item (1.21.1)",
            "'{}' 서바이벌 계획: 블록 {}개, 아이템 {}종 (1.21.1)",
            schem.name, schem.blocks.len(), wanted.len()
        )
    );
    print!("{}", report::render(&plan::plan(&wanted, &have)));
}
