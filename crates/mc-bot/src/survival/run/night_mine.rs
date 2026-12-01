//! Work at night, inside the sealed shelter: a 1x2 staircase down into the rock (never straight
//! down), mining the stone, coal and iron the plan still needs, and crafting or smelting what is
//! queued at a station put in a side nook. Every cell dug has solid rock all round it (except
//! the tunnel itself), so nothing opens to the surface or a cave; at dawn the way back up leads
//! to the shelter, whose door is opened as before.

use super::body::{Body, Fail, Res};
use super::ctx::Run;
use super::ground::{liquid, passable};
use super::safety::{no_lava_near, safe_to_dig};
use super::task::next_task_with;
use crate::nav::Cell;
use crate::survival::plan::Action;
use crate::world::BlockPos;
use std::collections::HashSet;

/// Columns of staircase at most (one night's work; the way back is as long).
const MAX_COLUMNS: usize = 40;
/// Never deeper than this (lava lies below, and the deepslate level is not for a night's work).
const MIN_Y: i32 = 5;
/// Ores the plan may ask for that the staircase takes when they lie next to it.
const ORES: [&str; 4] = ["coal_ore", "iron_ore", "deepslate_coal_ore", "deepslate_iron_ore"];
/// The four sides the staircase may turn to (the planned one first, when it is blocked).
const TURNS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// Rounds between two looks at the plan.
const REPLAN: u32 = 8;
/// Health under which the bot only seals and rests (see `care`).
const FIT: f32 = 12.0;

pub(super) struct Tunnel {
    dir: Option<(i32, i32)>,
    /// The cells stood in, shelter first.
    trail: Vec<Cell>,
    /// Cells that are part of the sealed area (dug or inside the shelter).
    open: HashSet<BlockPos>,
    done: bool,
    ores: Vec<String>,
    stone: bool,
    age: u32,
    tried: HashSet<String>,
    nook: bool,
    /// The reason line was written (once per tunnel).
    logged: bool,
    pub dug: u32,
}

impl Tunnel {
    /// A staircase dug on the surface (see `night::dig_stairs`): the night works in it, and the
    /// climb at dawn goes back up its cells.
    pub fn set_trail(&mut self, trail: Vec<Cell>) {
        // the stair works inside like any tunnel: its bottom is where the digging goes on
        self.trail = trail;
    }

    pub fn start(feet: Cell, dir: Option<(i32, i32)>) -> Tunnel {
        let mut open = HashSet::new();
        for dy in 0..2 {
            open.insert(BlockPos::new(feet.0, feet.1 + dy, feet.2));
            if let Some((dx, dz)) = dir {
                open.insert(BlockPos::new(feet.0 + dx, feet.1 + dy, feet.2 + dz));
            }
        }
        // no direction (a hut or a column): the work digs on from inside, on whichever side is closed in
        Tunnel { dir, trail: vec![feet], open, done: false, ores: Vec::new(), stone: false, age: REPLAN, tried: HashSet::new(), nook: false, logged: false, dug: 0 }
    }
}

impl<B: Body> Run<B> {
    /// A cell of solid rock: not air, liquid or a falling block.
    fn rock(&self, p: BlockPos) -> bool {
        self.body.block(p).is_some_and(|n| !passable(n) && !liquid(n) && !super::ground::falls(n))
    }

    /// Whether breaking `p` leaves the sealed area closed: every side is rock or already inside.
    fn stays_sealed(&self, p: BlockPos, open: &HashSet<BlockPos>) -> bool {
        super::safety::SIDES.iter().all(|&s| {
            let n = p.offset(s);
            open.contains(&n) || self.rock(n)
        }) && no_lava_near(&|q| self.body.block(q), (p.x, p.y, p.z))
    }

    fn may_open(&self, p: BlockPos, open: &HashSet<BlockPos>) -> bool {
        if open.contains(&p) {
            return true;
        }
        let rules = self.rules();
        let body = &self.body;
        safe_to_dig(&|q| body.block(q), &rules, p) && self.stays_sealed(p, open)
    }

    /// Break `p` (when it is not open yet) and take it into the sealed area.
    fn open_cell(&mut self, t: &mut Tunnel, p: BlockPos) -> Res<()> {
        if t.open.contains(&p) {
            return Ok(());
        }
        self.body.dig(p)?;
        self.forget_placed(p);
        t.open.insert(p);
        t.dug += 1;
        Ok(())
    }

    /// What the plan still wants from the rock: the ores of its gather tasks, and stone.
    fn refresh_needs(&mut self, t: &mut Tunnel) {
        t.age = 0;
        // the night's work is planned from the whole goal: the stage in progress may be done
        let goal = if self.goal_wanted.is_empty() { self.wanted.clone() } else { self.goal_wanted.clone() };
        let plan = self.current_plan(&goal);
        let mut ores = Vec::new();
        let mut stone = false;
        for task in &plan.tasks {
            if let Action::Gather { blocks, .. } = &task.action {
                stone |= blocks.iter().any(|b| b == "stone" || b == "cobblestone");
                ores.extend(blocks.iter().filter(|b| ORES.contains(&b.as_str())).cloned());
            }
        }
        ores.sort();
        ores.dedup();
        // the cobblestone reserve is the night's block reserve: while it is short, stone is dug
        stone |= self.body.count("cobblestone") < crate::survival::goal::IRON_BLOCKS;
        t.ores = ores;
        t.stone = stone;
    }

    /// One more column down: dig the head, the foot and the cell below it ahead, step into the
    /// last. `false` when it may not be done (cave, liquid, gravel, depth, a way blocked).
    fn stair_down(&mut self, t: &mut Tunnel) -> Res<bool> {
        let (Some((dx, dz)), Some(&f)) = (t.dir, t.trail.last()) else { return Ok(false) };
        if f.1 - 1 < MIN_Y || t.trail.len() > MAX_COLUMNS {
            return Ok(false);
        }
        let cells = [1, 0, -1].map(|dy| BlockPos::new(f.0 + dx, f.1 + dy, f.2 + dz));
        if !cells.iter().all(|&c| self.may_open(c, &t.open)) {
            return Ok(false);
        }
        for c in cells {
            self.open_cell(t, c)?;
            self.lit_tunnel();
        }
        self.body.step((f.0 + dx, f.1 - 1, f.2 + dz))?;
        if std::env::var_os("SURVIVAL_DIAG").is_some() {
            self.say(format!("DIAG tunnel down to {:?} from {:?}", (f.0 + dx, f.1 - 1, f.2 + dz), f));
        }
        t.trail.push((f.0 + dx, f.1 - 1, f.2 + dz));
        match self.body.collect(&[], 5.0) {
            Ok(()) | Err(Fail::Soft(_)) => Ok(true),
            Err(e) => Err(e),
        }
    }

    /// One more column down, on the planned side or, when that side is blocked (gravel, lava, a
    /// cave), on the first side that is clear. `false` (the direction put back) when none is.
    fn stair_down_any_side(&mut self, t: &mut Tunnel) -> Res<bool> {
        if self.stair_down(t)? {
            return Ok(true);
        }
        let planned = t.dir;
        for side in TURNS {
            if Some(side) == planned {
                continue;
            }
            t.dir = Some(side);
            if self.stair_down(t)? {
                return Ok(true);
            }
        }
        t.dir = planned;
        Ok(false)
    }

    /// Ores of the plan within reach that can be taken without opening the sealed area.
    fn take_ores(&mut self, t: &mut Tunnel) -> Res<bool> {
        let (x, y, z) = self.body.feet();
        let mut found = Vec::new();
        for (dx, dy, dz) in (-3..=3).flat_map(|a| (-2..=3).flat_map(move |b| (-3..=3).map(move |c| (a, b, c)))) {
            let p = BlockPos::new(x + dx, y + dy, z + dz);
            if self.body.block(p).is_some_and(|n| t.ores.iter().any(|o| o == n)) && self.may_open(p, &t.open) && self.body.can_reach(p) {
                found.push(p);
            }
        }
        let Some(&p) = found.first() else { return Ok(false) };
        self.open_cell(t, p)?;
        match self.body.collect(&[], 5.0) {
            Ok(()) | Err(Fail::Soft(_)) => Ok(true),
            Err(e) => Err(e),
        }
    }

    /// A 1x2 nook at the side of the tunnel, where a table or furnace can stand.
    fn dig_nook(&mut self, t: &mut Tunnel) -> Res<()> {
        let (Some((dx, dz)), Some(&f)) = (t.dir, t.trail.last()) else { return Ok(()) };
        if t.nook {
            return Ok(());
        }
        for (sx, sz) in [(-dz, dx), (dz, -dx)] {
            let cells = [0, 1].map(|dy| BlockPos::new(f.0 + sx, f.1 + dy, f.2 + sz));
            if cells.iter().all(|&c| self.may_open(c, &t.open)) && cells.iter().all(|&c| self.body.can_reach(c) || t.open.contains(&c)) {
                for c in cells {
                    self.open_cell(t, c)?;
                }
                t.nook = true;
                return Ok(());
            }
        }
        Ok(())
    }

    /// The next craft or smelt of the plan (raw food counts), done at a station in the tunnel.
    fn night_craft(&mut self, t: &mut Tunnel) -> Res<bool> {
        let mut wanted = if self.goal_wanted.is_empty() { self.wanted.clone() } else { self.goal_wanted.clone() };
        if let Some((item, n)) = self.food_wants() {
            wanted.insert(item, n);
        }
        let plan = self.current_plan(&wanted);
        let Some(task) = next_task_with(&plan, false) else { return Ok(false) };
        let station = match &task.action {
            Action::Craft { table, .. } => *table,
            Action::Smelt { .. } => true,
            _ => return Ok(false),
        };
        let key = format!("{:?}", task.action.output());
        if !t.tried.insert(key) {
            return Ok(false);
        }
        if station {
            self.dig_nook(t)?;
        }
        match self.execute(task, &mut super::explore::Explorer::default()) {
            Ok(()) => Ok(true),
            Err(Fail::Soft(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Why one cell of a tunnel may not be opened: the dig rule's name, or the seal's.
    fn cell_refusal(&self, c: BlockPos, open: &HashSet<BlockPos>) -> &'static str {
        if open.contains(&c) {
            return "already open";
        }
        let rules = self.rules();
        let body = &self.body;
        let has_sign = |_: (i32, i32, i32)| true;
        if let Some(why) = super::safety::dig_refusal(&|q| body.block(q), &rules, c, &has_sign) {
            return why;
        }
        if !self.stays_sealed(c, open) {
            return "the cell would open the sealed area";
        }
        "lava near"
    }

    /// The night has no safe work from here: say why, once per tunnel. For each side of the bot
    /// the first cell that refused (up, level, down) and the rule that refused it.
    fn note_no_work(&mut self, t: &mut Tunnel) {
        if t.logged {
            return;
        }
        t.logged = true;
        let f = self.body.feet();
        let mut sides = Vec::new();
        for &(dx, dz) in TURNS.iter() {
            let cells = [1, 0, -1].map(|dy| BlockPos::new(f.0 + dx, f.1 + dy, f.2 + dz));
            let refused = cells.iter().find(|&&c| !self.may_open(c, &t.open));
            let why = match refused {
                Some(&c) => format!("{:?} refused: {}", (c.x, c.y, c.z), self.cell_refusal(c, &t.open)),
                None => "all open".to_string(),
            };
            sides.push(format!("({dx},{dz}) {why}"));
        }
        self.say(format!("night: no safe work from {f:?} (ores {:?}, stone {}); sides: {}; resting", t.ores, t.stone, sides.join("; ")));
    }

    /// One piece of safe work; `false` when there is none (the caller rests). A mob in the
    /// tunnel or low health seals the bot in and ends the digging for the night.
    pub(super) fn night_round(&mut self, t: &mut Tunnel) -> Res<bool> {
        if t.done {
            return Ok(false);
        }
        if self.body.hostiles_near(self.body.feet(), 8.0) > 0 {
            self.say("a mob near the tunnel: sealing in until dawn");
            self.seal_niche()?;
            t.done = true;
            return Ok(false);
        }
        if self.body.health() < FIT {
            self.mind_health()?;
            t.done = self.hurt;
            return Ok(false);
        }
        if self.body.free_slots() < 2 {
            t.done = true;
            return Ok(false);
        }
        if t.age >= REPLAN {
            self.refresh_needs(t);
        }
        t.age += 1;
        if self.night_craft(t)? {
            return Ok(true);
        }
        if t.ores.is_empty() && !t.stone {
            self.note_no_work(t);
            return Ok(false);
        }
        let worked = match self.take_ores(t).and_then(|ore| if ore { Ok(true) } else { self.stair_down_any_side(t) }) {
            Ok(w) => w,
            Err(Fail::Soft(_)) => false,
            Err(e) => return Err(e),
        };
        t.done = !worked;
        if !worked {
            self.note_no_work(t);
        }
        Ok(worked)
    }

    /// Back up the staircase to the shelter (walls put up against a mob are dug again).
    pub(super) fn climb_out(&mut self, t: &Tunnel) -> Res<()> {
        for &cell in t.trail.iter().rev().skip(1) {
            for dy in 0..2 {
                let p = BlockPos::new(cell.0, cell.1 + dy, cell.2);
                if self.body.block(p).is_some_and(|n| !passable(n)) {
                    match self.body.dig(p) {
                        Ok(()) | Err(Fail::Soft(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
            }
            if self.body.step(cell).is_err() {
                break;
            }
        }
        Ok(())
    }
}
