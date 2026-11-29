//! Plain-text rendering of a plan, in the active language.

use super::graph::{Action, Dimension, ManualReason, SurvivalPlan, Task};
use crate::tr;
use std::collections::BTreeMap;
use std::fmt::Write;

fn dimension_name(d: Dimension) -> String {
    match d {
        Dimension::Overworld => tr!("Overworld", "오버월드"),
        Dimension::Nether => tr!("Nether", "네더"),
        Dimension::End => tr!("End", "엔드"),
    }
}

fn why(reason: ManualReason, hint: &str) -> String {
    match reason {
        ManualReason::MobDrop => tr!("comes from animals or monsters", "동물·몬스터에게서 얻는 아이템"),
        ManualReason::Loot => tr!("found in structure chests or loot", "구조물 상자 등 전리품"),
        ManualReason::SilkTouch => tr!("needs a Silk Touch tool", "섬세한 손길 도구가 필요"),
        ManualReason::FillBucket => tr!("fill the bucket at a source", "원천에서 양동이를 채우기"),
        ManualReason::NoSource => tr!("no automated source (trading, fishing, loot, ...)", "자동으로 구할 방법 없음(거래·낚시·전리품 등)"),
        ManualReason::WorldAction if !crate::i18n::is_ko() => hint.to_string(),
        ManualReason::WorldAction => {
            let korean = [
                ("powder", "콘크리트 가루를 물 옆에 놓아 굳힌 뒤 곡괭이로 캐기"),
                ("oxidize", "설치한 구리가 산화할 때까지 기다리기"),
                ("axe on", "설치한 블록에 도끼 사용"),
                ("shears", "설치한 호박에 가위 사용"),
                ("shovel", "건축 위치의 흙에 삽 사용"),
                ("hoe", "건축 위치의 흙에 괭이 사용"),
            ];
            korean.iter().find(|(k, _)| hint.contains(k)).map_or(hint, |k| k.1).to_string()
        }
    }
}

fn amounts(list: &[(String, u32)], times: u32) -> String {
    list.iter().map(|(i, n)| format!("{} {i}", n * times)).collect::<Vec<_>>().join(" + ")
}

/// One task as a line, without its number and dependencies.
pub fn describe(action: &Action) -> String {
    match action {
        Action::Gather { item, count, blocks, breaks, random_drop, tool, dimension, .. } => {
            let tool = tool.as_ref().map_or_else(|| tr!("by hand", "맨손"), |t| t.item.clone());
            let about = if *random_drop { "~" } else { "" };
            let place = if *dimension == Dimension::Overworld { String::new() } else { format!(" [{}]", dimension_name(*dimension)) };
            let from = blocks.join("/");
            tr!("gather {} {}: break {}{} {} ({}){}", "채집 {} {}: {}{}개 파기 {} ({}){}", count, item, about, breaks, from, tool, place)
        }
        Action::Craft { item, per_craft, times, table, inputs, .. } => {
            let at = if *table { tr!(" [crafting table]", " [제작대]") } else { String::new() };
            tr!("craft {} {} from {}{}", "제작 {} {} ← {}{}", per_craft * times, item, amounts(inputs, *times), at)
        }
        Action::Smelt { item, count, input, fuel, fuel_count } => {
            tr!("smelt {} {} from {} (fuel: {} {})", "굽기 {} {} ← {} (연료: {} {})", count, item, input, fuel_count, fuel)
        }
        Action::Hunt { item, count, mobs, kills, hostile, .. } => {
            let kind = if *hostile { tr!(" (monsters)", " (몬스터)") } else { String::new() };
            tr!("hunt {} {}: about {} kills of {}{}", "사냥 {} {}: {}마리 안팎 ({}){}", count, item, kills, mobs.join("/"), kind)
        }
        Action::Smith { item, count, inputs } => {
            tr!("smithing table: {} {} from {}", "대장장이 작업대: {} {} ← {}", count, item, amounts(inputs, *count))
        }
        Action::Manual { item, count, reason, hint, .. } => {
            tr!("YOU: {} {} - {}", "직접: {} {} - {}", count, item, why(*reason, hint))
        }
    }
}

fn task_line(t: &Task, width: usize) -> String {
    let mut line = format!("{:>width$}. {}", t.id + 1, describe(&t.action));
    if !t.deps.is_empty() {
        let deps: Vec<String> = t.deps.iter().map(|d| (d + 1).to_string()).collect();
        let _ = write!(line, "  <{}>", deps.join(","));
    }
    line
}

fn listing(map: &BTreeMap<String, u32>) -> String {
    map.iter().map(|(i, n)| format!("{n} {i}")).collect::<Vec<_>>().join(", ")
}

pub fn render(plan: &SurvivalPlan) -> String {
    let mut out = tr!("{} tasks, in order (<n> = needs task n first)", "작업 {}개, 실행 순서 (<n> = n번 작업이 먼저 필요)", plan.tasks.len()) + "\n";
    let width = plan.tasks.len().to_string().len();
    for t in &plan.tasks {
        out += &(task_line(t, width) + "\n");
    }
    let mut far: BTreeMap<Dimension, BTreeMap<String, u32>> = BTreeMap::new();
    let mut by_hand: BTreeMap<String, u32> = BTreeMap::new();
    let mut ticks = 0u64;
    for t in &plan.tasks {
        match &t.action {
            Action::Gather { item, count, dimension, dig_ticks, .. } => {
                ticks += dig_ticks;
                if *dimension != Dimension::Overworld {
                    *far.entry(*dimension).or_default().entry(item.clone()).or_default() += count;
                }
            }
            Action::Manual { item, count, .. } => *by_hand.entry(item.clone()).or_default() += count,
            _ => {}
        }
    }
    let minutes = ticks.div_ceil(1200);
    out += &("\n".to_string() + &tr!("digging time alone: about {} min (no walking or searching)", "순수 채굴 시간: 약 {}분 (이동·탐색 제외)", minutes) + "\n");
    for (d, items) in &far {
        out += &(tr!("needs the {}: {}", "{} 필요: {}", dimension_name(*d), listing(items)) + "\n");
    }
    let sections = [
        (tr!("you have to provide", "직접 준비해야 하는 것"), &by_hand),
        (tr!("used from your inventory", "보유 아이템 사용"), &plan.from_inventory),
        (tr!("left over afterwards", "끝나고 남는 것"), &plan.leftovers),
    ];
    for (title, items) in sections {
        if !items.is_empty() {
            let _ = writeln!(out, "{title}: {}", listing(items));
        }
    }
    if !plan.unobtainable.is_empty() {
        out += &(tr!("NOT obtainable in survival:", "서바이벌에서 구할 수 없음:") + "\n");
        for b in &plan.unobtainable {
            let via = if b.chain.len() > 1 { format!("  ({})", b.chain.join(" <- ")) } else { String::new() };
            let _ = writeln!(out, "  {} {}{via}", b.count, b.item);
        }
    }
    out
}
