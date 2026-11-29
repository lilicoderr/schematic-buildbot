//! The text of `build-bot nether ... --dry-run`: plans made on an ideal flat site, offline.

use super::cast_frame::{plan_frame_cast, CastStep, FramePlan};
use super::frame::{Axis, Frame};
use super::materials::{readiness, trip};
use super::portal_build::{script, BuildStep, OBSIDIAN_BLOCKS, TEMP_BLOCKS};
use super::world::View;
use crate::survival::act::tables::nutrition;
use crate::survival::plan::{Inventory, SurvivalPlan};
use crate::tr;
use crate::world::BlockPos;
use std::fmt::Write;

/// Stone up to y = 63, air above: the site both dry runs assume.
pub struct FlatSite;

impl View for FlatSite {
    fn block(&self, p: BlockPos) -> Option<&'static str> {
        Some(if p.y <= 63 { "stone" } else { "air" })
    }
    fn fluid_level(&self, _: BlockPos) -> Option<u8> {
        None
    }
}

/// The frame of the dry runs: coordinates are printed relative to its bottom corner.
pub fn sample_frame() -> Frame {
    Frame { origin: BlockPos::new(0, 64, 0), axis: Axis::X, front: 1 }
}

fn rel(p: BlockPos) -> String {
    let o = sample_frame().origin;
    format!("{},{},{}", p.x - o.x, p.y - o.y, p.z - o.z)
}

fn cell(c: (i32, i32, i32)) -> String {
    rel(BlockPos::new(c.0, c.1, c.2))
}

fn header() -> String {
    tr!(
        "offline plan on an ideal flat site; coordinates are along,up,out from the frame's bottom corner. NOT live-tested.",
        "평평한 가상 부지의 오프라인 계획. 좌표는 틀 아래 모서리 기준 (가로,높이,앞). 실제 서버에서 미검증."
    )
}

/// Building a portal from ten carried obsidian.
pub fn portal_text() -> String {
    let mut out = header();
    out.push('\n');
    out += &tr!(
        "carry: {} obsidian, {} temporary blocks, flint_and_steel",
        "준비물: 흑요석 {}개, 임시 블록 {}개, 부싯돌과 부시",
        OBSIDIAN_BLOCKS, TEMP_BLOCKS
    );
    out.push('\n');
    for (n, step) in script(&sample_frame()).iter().enumerate() {
        let line = match step {
            BuildStep::Stand(c) => format!("stand {}", cell(*c)),
            BuildStep::Obsidian(p) => format!("obsidian {}", rel(*p)),
            BuildStep::Temp(p) => format!("temp {}", rel(*p)),
            BuildStep::Hang { support, face } => format!("obsidian {}", rel(support.offset(*face))),
            BuildStep::Remove(p) => format!("remove {}", rel(*p)),
            BuildStep::Light(p) => format!("light on top of {}", rel(*p)),
        };
        let _ = writeln!(out, "{:3} {line}", n + 1);
    }
    out
}

pub fn cast_plan() -> Result<FramePlan, String> {
    plan_frame_cast(&FlatSite, &sample_frame(), (1, 64, 8))
}

/// Casting the frame in place (no diamond pickaxe). `all` lists every step.
pub fn cast_text(plan: &FramePlan, all: bool) -> String {
    let count = |f: &dyn Fn(&CastStep) -> bool| plan.steps.iter().filter(|s| f(s)).count();
    let mut out = header();
    out.push('\n');
    out += &tr!(
        "carry: up to {} cobblestone, 2 buckets (one filled with water), flint_and_steel; {} lava sources within reach on foot; Overworld only",
        "준비물: 조약돌 최대 {}개, 양동이 2개(하나는 물), 부싯돌과 부시; 걸어서 닿는 용암 원천 {}곳; 오버월드 전용",
        plan.temp_blocks, plan.lava_buckets
    );
    out.push('\n');
    out += &tr!(
        "{} steps: {} walks, {} placements, {} casts, {} digs",
        "{}단계: 이동 {}, 설치 {}, 주조 {}, 파기 {}",
        plan.steps.len(),
        count(&|s| matches!(s, CastStep::Stand(_))),
        count(&|s| matches!(s, CastStep::Place { .. })),
        count(&|s| matches!(s, CastStep::Cast(_))),
        count(&|s| matches!(s, CastStep::Dig(_)))
    );
    out.push('\n');
    for (n, step) in plan.steps.iter().enumerate() {
        let line = match step {
            CastStep::Cast(c) => format!("cast obsidian {} from {}", rel(c.target), cell(c.stand)),
            _ if !all => continue,
            CastStep::Stand(c) => format!("stand {}", cell(*c)),
            CastStep::Place { support, face } => format!("temp {}", rel(support.offset(*face))),
            CastStep::Dig(p) => format!("remove {}", rel(*p)),
        };
        let _ = writeln!(out, "{:4} {line}", n + 1);
    }
    out
}

/// The Nether part of a survival plan and what is still missing for the trip.
pub fn trip_text(plan: &SurvivalPlan, have: &Inventory) -> String {
    let t = trip(plan);
    if t.gathers.is_empty() {
        return tr!("this plan needs nothing from the Nether", "이 계획에는 네더에서 구할 것이 없습니다") + "\n";
    }
    let mut out = tr!("gather in the Nether:", "네더에서 채집:") + "\n";
    for g in &t.gathers {
        let tool = g.tool.as_ref().map_or(String::new(), |(name, _)| format!(" ({name})"));
        let _ = writeln!(out, "  {} x {}{tool}", g.count, g.item);
    }
    let count = |item: &str| {
        let tools = have.tools.iter().filter(|x| x.0 == item).count() as i32;
        have.items.get(item).map_or(0, |&n| n.min(1_000_000) as i32) + tools
    };
    let food = have.items.keys().filter(|n| nutrition(n).is_some()).map(|n| count(n)).sum();
    let r = readiness(&t, &count, food);
    for b in &r.blockers {
        out += &(tr!("still needed: {}", "아직 필요: {}", b) + "\n");
    }
    for w in &r.warnings {
        out += &(tr!("warning: {}", "주의: {}", w) + "\n");
    }
    out
}
