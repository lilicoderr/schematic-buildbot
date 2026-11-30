//! Running the planners on a live bot (the `bridge_trial` example, and the hooks other modules
//! call): one client tick per call, one move per tick.
use super::bridge::{Bridge, Opts, Stop};
use crate::survival::combat::grid::Grid;
use super::clutch::{Clutch, Dim, Kit};
use super::knock::Recovery;
use super::phys::Rig;
use crate::survival::act::error::{fail, Result};
use crate::survival::act::ids;
use crate::survival::act::place::cursor;
use crate::survival::combat::fighter::Fighter;
use crate::survival::combat::kit::{self, FILLERS};
use crate::survival::combat::world_grid::WorldGrid;
use crate::world::{look_at, Vec3};

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub placed: i32,
    pub ticks: u32,
    pub fell_back: bool,
    pub clutches: u32,
    pub saves: u32,
    pub done: bool,
    /// Why it ended when not done: "stuck", "no blocks", "ticks".
    pub reason: &'static str,
}

/// Print the per-tick state of a bridge to stderr (the `--trace` flag of `bridge_trial`).
pub static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The bot died: ask for the respawn, wait to be placed again and start from a clean slate.
pub fn revive(f: &mut Fighter) -> Result<bool> {
    let ok = f.hands.come_back().is_ok();
    f.tracker.forget_all();
    f.sense();
    Ok(ok)
}

/// Move a stack of blocks into the hotbar and hold it (the kit may sit in the main inventory).
fn hold_blocks(f: &mut Fighter, item: &str) -> Result<()> {
    f.hands.equip(item)
}

pub fn block_in_kit(f: &Fighter) -> Option<&'static str> {
    FILLERS.iter().copied().find(|n| f.hands.count_of(n) > 0)
}

/// One tick of acting on `act` for `f`: sneak state, the move (placement before or after it as
/// planned) and the packets. The body is the bot's own physics, so nothing here ever hovers.
fn apply(f: &mut Fighter, rig: &mut Rig, act: &super::bridge::Act, item: Option<&str>, bucket: Option<(&str, Vec3)>) -> Result<()> {
    if act.sneak != rig.sneak {
        rig.sneak = act.sneak;
        f.hands.client.set_sneak(act.sneak)?;
    }
    if let Some((name, at)) = bucket {
        // the bucket's ray is the look direction: turn, then a plain use-item
        f.hands.equip(name)?;
        let (yaw, pitch) = look_at(rig.eye(), at);
        f.hands.client.yaw = yaw;
        f.hands.client.pitch = pitch;
        f.hands.client.send_pos_look(rig.body.on_ground)?;
        f.hands.client.seq += 1;
        let b = crate::survival::act::eat::use_item_packet(f.hands.client.seq, yaw, pitch);
        f.hands.client.conn.send(ids::SB_USE_ITEM, b.as_slice())?;
    }
    if let Some(p) = act.aim {
        let (yaw, pitch) = look_at(rig.eye(), p);
        f.hands.client.yaw = yaw;
        f.hands.client.pitch = pitch;
    }
    let send_place = |f: &mut Fighter| -> Result<()> {
        if let (Some((support, face)), Some(i)) = (act.place, item) {
            f.hands.equip(i)?;
            let point = act.aim.unwrap_or(support.center());
            f.hands.client.use_item_on(support, face, cursor(support, point))?;
        }
        Ok(())
    };
    if act.first {
        send_place(f)?;
    }
    let grid = WorldGrid::new(f.hands.client.ver.tables, &f.hands.client.chunks, rig.body.feet);
    let walk = if act.block { (act.walk.0 * 0.2, act.walk.1 * 0.2) } else { act.walk };
    rig.step(&grid, walk, act.jump);
    f.body = rig.body;
    f.hands.client.feet = rig.body.feet;
    f.hands.client.send_pos_look(rig.body.on_ground)?;
    if !act.first {
        send_place(f)?;
    }
    f.hands.tick()
}

/// Bridge `n` blocks in `dir` (an axis or a diagonal), recovering from blows. Never starts
/// without the blocks, stops when they run out.
pub fn bridge(f: &mut Fighter, dir: (i32, i32), n: i32, opts: Opts, up: bool, dim: Dim) -> Result<Report> {
    f.sense();
    let Some(item) = block_in_kit(f) else { return fail("no blocks to bridge with") };
    let mut b = match Bridge::new(opts, dir, up, n, kit::blocks(&f.hands)) {
        Ok(b) => b,
        Err(e) => return fail(e),
    };
    let mut rec = Recovery { fell_from: f.body.feet.y, level: f.body.feet.y.round() as i32 - 1, ..Recovery::default() };
    let mut rig = Rig { body: f.body, sneak: false };
    let mut report = Report::default();
    let trace = TRACE.load(std::sync::atomic::Ordering::Relaxed);
    let mut last = (0, f.body.feet, 0u32, std::time::Instant::now());
    if trace {
        eprintln!("start item={item} blocks={} feet={:?} dead={}", kit::blocks(&f.hands), f.body.feet, f.hands.client.is_dead());
    }
    hold_blocks(f, item)?;
    if trace {
        eprintln!("held ok");
    }
    while b.stop() == Stop::Running && report.ticks < 20 * (n as u32 + 10) * 4 {
        f.sense();
        f.hands.alive()?;
        // a hard limit whatever the planner is doing: no block and no 0.5 blocks of movement for
        // 3 s (60 ticks, or the same in seconds when a tick blocks) ends the command
        if b.placed != last.0 || f.body.feet.dist(last.1) > 0.5 {
            last = (b.placed, f.body.feet, report.ticks, std::time::Instant::now());
        } else if report.ticks - last.2 >= 60 || last.3.elapsed() >= std::time::Duration::from_secs(3) {
            report.reason = "stuck";
            break;
        }
        rig.body = f.body;
        let blocks = kit::blocks(&f.hands);
        let grid = WorldGrid::new(f.hands.client.ver.tables, &f.hands.client.chunks, rig.body.feet);
        let kit_now = Kit { blocks, water: f.hands.count_of("water_bucket") > 0, soft: false };
        let mut bucket = None;
        let act = match rec.step(&grid, &rig, dim, kit_now) {
            Some((act, c)) => {
                bucket = bucket_use(c);
                act
            }
            None => b.step(&rig, &grid, blocks, !f.tracker.projectiles().is_empty()),
        };
        if trace {
            let h = &f.hands;
            let held = h.inv.held().map_or("-".to_string(), |s| format!("{}x{}", h.item_name(s.item), s.count));
            let sup = b.support_of(&grid, rig.body.feet);
            eprintln!(
                "t{:04} feet=({:.2},{:.2},{:.2}) ground={} support={:?}/{:?} mode={:?} idle={} place={:?} aim={} walk=({:.2},{:.2}) sneak={} block={} bucket={} held={} blocks={} placed={} refused={} fell_back={} arrows={}",
                report.ticks, rig.body.feet.x, rig.body.feet.y, rig.body.feet.z, rig.body.on_ground, sup, grid.kind(sup), b.opts.mode, b.idle, act.place, act.aim.is_some(),
                act.walk.0, act.walk.1, act.sneak, act.block, bucket.is_some(), held, blocks, b.placed, b.refused, b.fell_back, !f.tracker.projectiles().is_empty()
            );
        }
        apply(f, &mut rig, &act, Some(item), bucket)?;
        report.ticks += 1;
        if blocks == 0 {
            report.reason = "no blocks";
            break;
        }
    }
    if report.reason.is_empty() && b.stop() == Stop::Stuck {
        report.reason = "stuck";
    }
    if report.reason.is_empty() && b.stop() == Stop::Running {
        report.reason = "ticks";
    }
    Ok(Report { placed: b.placed, fell_back: b.fell_back, clutches: rec.clutches, saves: rec.saves, done: b.stop() == Stop::Done, ..report })
}

/// The hook other modules call when the bot was knocked off (or is falling): one tick of
/// clutching. Returns whether something was done.
pub fn clutch_tick(f: &mut Fighter, rec: &mut Recovery, dim: Dim) -> Result<bool> {
    f.sense();
    let mut rig = Rig { body: f.body, sneak: false };
    let blocks = kit::blocks(&f.hands);
    let grid = WorldGrid::new(f.hands.client.ver.tables, &f.hands.client.chunks, rig.body.feet);
    let kit_now = Kit { blocks, water: f.hands.count_of("water_bucket") > 0, soft: false };
    let Some((act, c)) = rec.step(&grid, &rig, dim, kit_now) else { return Ok(false) };
    let item = block_in_kit(f);
    apply(f, &mut rig, &act, item, bucket_use(c))?;
    Ok(true)
}

fn bucket_use(c: Clutch) -> Option<(&'static str, Vec3)> {
    match c {
        Clutch::Water { aim, .. } => Some(("water_bucket", aim)),
        Clutch::PickUp { at } => Some(("bucket", at.center())),
        _ => None,
    }
}

/// No ground path to `goal`: bridge the gap toward it (Max mode, shield when ghasts or
/// skeletons are about): the level run, then the stairs up to a higher far side, with a rail on
/// the hazard side when the blocks allow it. A lower far side is a step off the last block, left
/// to the walker. Err says why not.
pub fn cross_gap(f: &mut Fighter, goal: Vec3, ground_path: bool, threats: bool, dim: Dim) -> Result<Report> {
    f.sense();
    let plan = {
        let grid = WorldGrid::new(f.hands.client.ver.tables, &f.hands.client.chunks, f.body.feet);
        super::gap::plan_in(&grid, f.body.feet, goal, ground_path, threats, kit::blocks(&f.hands), dim)
    };
    let c = match plan {
        Ok(c) => c,
        Err(why) => return fail(why),
    };
    let mut total = Report { done: true, ..Report::default() };
    for (n, up) in c.legs() {
        let opts = if up { Opts { mode: super::bridge::Mode::Speed, ..c.opts } } else { c.opts };
        let r = bridge(f, c.dir, n, opts, up, dim)?;
        total = Report { placed: total.placed + r.placed, ticks: total.ticks + r.ticks, fell_back: total.fell_back | r.fell_back, clutches: total.clutches + r.clutches, saves: total.saves + r.saves, done: r.done, reason: r.reason };
        if !r.done {
            return Ok(total);
        }
    }
    if c.rail {
        rail_behind(f, &c);
    }
    Ok(total)
}

/// Best effort: curb blocks on the sides of the last cells of the level run, from the end of the
/// bridge (ghast fireballs and blows then have less to push the bot off with). Failures are
/// ignored; the bridge itself is already across.
fn rail_behind(f: &mut Fighter, c: &super::gap::Crossing) {
    let Some(item) = block_in_kit(f) else { return };
    let feet = f.body.feet;
    let (bx, by, bz) = (feet.x.floor() as i32, feet.y.floor() as i32 - 1, feet.z.floor() as i32);
    let side = if c.dir.0 != 0 { (0, 1) } else { (1, 0) };
    for back in 0..3 {
        for s in [-1, 1] {
            let at = crate::world::BlockPos::new(bx - c.dir.0 * back + side.0 * s, by, bz - c.dir.1 * back + side.1 * s);
            let _ = f.hands.place_block(item, at);
        }
    }
}
