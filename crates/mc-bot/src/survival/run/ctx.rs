//! [`Run`]: the state every part of the loop works on.

use super::body::{Body, Fail, Res};
use super::guard::Guard;
use super::moves::Gear;
use super::protect::{Area, Rules};
use super::safety::at;
use crate::world::BlockPos;
use super::state::State;
use super::wood::Woods;
use std::time::{Duration, Instant};

/// The most silence allowed: a status line is printed at least this often while a run works.
pub const BEAT: Duration = Duration::from_secs(20);

/// Blocks the bot places under itself, cheapest first.
/// Placed blocks the state file keeps (each is a line of about 20 bytes).
pub const MAX_PLACED: usize = 8192;

pub const SCAFFOLD: [&str; 8] =
    ["dirt", "netherrack", "andesite", "diorite", "granite", "tuff", "cobbled_deepslate", "cobblestone"];

pub type Hint = Box<dyn Fn(i32, i32) -> Option<(i32, i32)>>;

pub struct Run<B: Body> {
    pub body: B,
    pub guard: Box<dyn Guard<B>>,
    pub state: State,
    /// Which woods stand in for oak.
    pub woods: Woods,
    /// Making room: gathering goes on until the last slot.
    pub squeeze: bool,
    /// Plan walks only, never digging (set while leaving a walled pit).
    pub walk_only: bool,
    /// Areas the user protected: nothing is dug or placed there.
    pub protected: Vec<Area>,
    /// The only areas gathering may dig; `None` does not limit it (the commands always ask).
    pub within: Option<Vec<Area>>,
    /// Where to look for wood, from the world seed the user gave: position to a place.
    pub wood_hint: Option<Hint>,
    /// Nether fortress positions from the world seed the user gave (empty without one).
    pub fortresses: Vec<(i32, i32)>,
    /// Stronghold positions from the world seed the user gave (empty without one).
    pub strongholds: Vec<(i32, i32)>,
    /// The bed strike on the perched dragon: `None` is the default (on for a speedrun with 5 beds).
    pub bed_strike: Option<bool>,
    /// `--xray` (default off): ores may be targets without an open face, still reached only by
    /// safe digging. Switched off for the run after [`super::find::XRAY_FAKE_LIMIT`] ores that were
    /// not there.
    pub xray: bool,
    /// Ore targets that turned out not to be ore when the bot got to them (fake ores).
    pub fake_ores: u32,
    /// The night (day number) whose "no shelter step" diagnostic line was written.
    pub(super) night_noted: Option<i64>,
    /// Raw food items whose hunt found no animal after its bounded tries: left out of the goal
    /// (and logged) so the run goes on with the rest. Cleared when a hunt for them succeeds.
    pub(super) no_prey: std::collections::BTreeSet<String>,
    /// The bound of the placed records was reported (once).
    pub(super) placed_full_noted: bool,
    /// How long a gathering may go with no item gained and no step taken before it gives up
    /// and says why (the runner then moves on to the next task).
    pub(super) no_progress_limit: std::time::Duration,
    /// The night check runs (from `upkeep`): not entered again from inside it.
    pub(super) in_night: bool,
    /// Where the portal stands in each dimension the bot has used one in (the way back).
    pub portal_in: std::collections::HashMap<crate::survival::nether::dimension::Dim, crate::nav::Cell>,
    /// The stronghold's End portal block the bot entered through (to come back after a death).
    pub end_portal: Option<crate::nav::Cell>,
    /// Where the bot began to dig into the stronghold.
    pub stronghold_dive: Option<crate::nav::Cell>,
    pub log: Box<dyn FnMut(&str)>,
    /// The run stops (resumably) once this passes.
    pub deadline: Option<Instant>,
    /// Stations the plan still has crafting or smelting for: they are not taken along.
    pub keep_stations: Vec<String>,
    /// The task being worked on, and when the last status line was printed (see `heartbeat`).
    pub task_label: String,
    pub(super) last_beat: Option<Instant>,
    /// The rest of the vein being followed (see `vein`), nearest first.
    pub(super) vein: Vec<BlockPos>,
    /// May the loop go after monsters for their drops (string, bone, gunpowder)? At night only.
    pub hunt_hostile: bool,
    /// The early food step: a hunt takes only the animals in sight and never walks to find one.
    pub hunt_in_sight: bool,
    /// The crop field being tended, once there is one.
    pub(super) farm: Option<crate::nav::Cell>,
    /// When food chores (breeding, farming) last ran, and when animals were last bred.
    pub(super) chores_at: Option<Instant>,
    pub(super) bred_at: Option<Instant>,
    /// Tunnel blocks dug since the last torch.
    pub(super) dark: u32,
    /// Hurt: no risky work until healed (see `care`).
    pub(super) hurt: bool,
    /// How water on the way is treated (set per crossing by `cross_water`).
    pub water: super::moves::WaterMode,
    /// The (x, z) a long walk is heading to, for telling why no way was found.
    pub(super) toward: Option<(i32, i32)>,
    /// Breath, tracked from the time spent with the head under water.
    pub breath: crate::swim::Breath,
    /// The last cell seen under the open sky: the way out of a cave.
    pub(super) surface: Option<crate::nav::Cell>,
    /// The cell whose sides were sealed for the rest, and what the last death cost (items).
    pub(super) niche: Option<crate::nav::Cell>,
    pub(super) lost_items: u32,
    /// The night (day number) in which no shelter could be made.
    pub(super) shelter_failed: Option<i64>,
    /// A hut may be built after a refused staircase. Off in play: the hut's live checks failed
    /// (0 of 5), so a refused staircase is tried again later. On only for the live hut check.
    pub(super) hut_ok: bool,
    /// Where the failed shelter was tried, and how many blocks were carried then: a new try waits
    /// for a new spot or for more blocks (see `night::shelter_retry_due`).
    pub(super) shelter_spot: Option<(crate::nav::Cell, u32)>,
    /// The night (day number) in which a bed was tried already.
    pub(super) bed_tried: Option<i64>,
    /// What the run is after (the night work looks in the plan of it for stone, coal and iron).
    pub(super) wanted: std::collections::BTreeMap<String, u32>,
    /// The whole goal's wanted list (the night's digging is planned from it, not from the stage).
    pub goal_wanted: std::collections::BTreeMap<String, u32>,
    /// `--allow-gather-anywhere`: others' builds may be dug (see `Rules::anywhere`).
    pub anywhere: bool,
    /// Watchdog stalls in a row without a gain (see `gather::leave_stalled_spot`).
    pub(super) stall_level: u32,
    /// Game seconds spent sealed in a shelter with nothing to do, and sealed but working.
    pub sealed_idle_secs: f64,
    pub sealed_work_secs: f64,
    /// The early order is running: the spare shelter blocks are kept from late afternoon on.
    pub prepare: bool,
    /// Food and readiness gates (off in `new`, on in `survive_until`).
    pub gates: super::readiness::Gates,
    /// Answers of the dig rules for one gather task (the bot's own tunnels change nothing in them).
    pub(super) dig_ok: std::collections::HashMap<crate::world::BlockPos, bool>,
    /// The sign-of-people answers kept alongside `dig_ok` (a block of space is scanned once per task).
    pub(super) sign_ok: std::collections::HashMap<(i32, i32, i32), bool>,
}

impl<B: Body> Run<B> {
    pub fn new(body: B, state: State) -> Self {
        // the portals of an earlier session (the state file is bound to this world already)
        let portal_in = state
            .portal_in
            .iter()
            .filter_map(|(d, &c)| crate::survival::nether::dimension::Dim::parse(d).map(|d| (d, c)))
            .collect();
        let end_portal = state.end_portal;
        Run {
            body,
            guard: Box::new(super::guard::NoGuard),
            state,
            woods: Woods::default(),
            squeeze: false,
            walk_only: false,
            water: Default::default(),
            toward: None,
            breath: Default::default(),
            protected: Vec::new(),
            within: None,
            wood_hint: None,
            fortresses: Vec::new(),
            strongholds: Vec::new(),
            bed_strike: None,
            xray: false,
            fake_ores: 0,
            night_noted: None,
            no_prey: std::collections::BTreeSet::new(),
            placed_full_noted: false,
            // game time: at a higher tick rate the same game seconds take less wall time
            no_progress_limit: crate::tick::game_wait(NO_PROGRESS_LIMIT),
            in_night: false,
            portal_in,
            end_portal,
            stronghold_dive: None,
            log: Box::new(|_| {}),
            deadline: None,
            keep_stations: Vec::new(),
            task_label: String::new(),
            last_beat: None,
            vein: Vec::new(),
            hunt_hostile: false,
            hunt_in_sight: false,
            farm: None,
            chores_at: None,
            bred_at: None,
            dark: 0,
            hurt: false,
            surface: None,
            niche: None,
            lost_items: 0,
            shelter_failed: None,
            hut_ok: std::env::var_os("SURVIVAL_FORCE_HUT").is_some(),
            shelter_spot: None,
            bed_tried: None,
            wanted: Default::default(),
            goal_wanted: Default::default(),
            anywhere: false,
            stall_level: 0,
            sealed_idle_secs: 0.0,
            sealed_work_secs: 0.0,
            prepare: false,
            gates: Default::default(),
            dig_ok: std::collections::HashMap::new(),
            sign_ok: std::collections::HashMap::new(),
        }
    }

    /// Remember where the portal of `dim` stands, in memory and in the state file (so a restart
    /// walks back to it instead of searching the whole way).
    pub fn note_portal(&mut self, dim: crate::survival::nether::dimension::Dim, at: crate::nav::Cell) {
        self.portal_in.insert(dim, at);
        self.state.portal_in.insert(dim.name().to_string(), at);
        self.state.save();
    }

    /// Remember the stronghold's End portal block the bot entered through.
    pub fn note_end_portal(&mut self, at: crate::nav::Cell) {
        self.end_portal = Some(at);
        self.state.end_portal = Some(at);
        self.state.save();
    }

    /// The bot came out of a portal: every remembered place belongs to the other dimension
    /// (the surface, the sealed niche, the farm, the vein being followed, cached dig verdicts).
    pub fn dimension_changed(&mut self) {
        self.surface = None;
        self.niche = None;
        self.farm = None;
        self.vein.clear();
        self.dig_ok.clear();
        self.sign_ok.clear();
    }

    pub fn say(&mut self, text: impl AsRef<str>) {
        (self.log)(text.as_ref());
    }

    pub fn gear(&self) -> Gear {
        let inv = self.body.carried();
        let tools = inv.tools.iter().map(|t| t.0.clone()).collect();
        let scaffold = SCAFFOLD.iter().filter_map(|s| inv.items.get(*s)).sum();
        Gear { tools, scaffold, may_dig: !self.walk_only, water: self.water, rules: self.rules(), checked: Default::default(), signs: Default::default(), beds: false }
    }

    /// What may not be damaged, and what is the bot's own.
    pub fn rules(&self) -> Rules {
        // a record only counts while what it records is still there (or is not loaded)
        let still = |c: &(i32, i32, i32), name: &str| self.body.block(at(*c)).is_none_or(|b| b == name);
        let stations = self.state.stations.iter().filter(|s| still(s.1, s.0)).map(|s| s.1);
        let chests = self.state.chests.iter().map(|c| &c.0).filter(|c| still(c, "chest"));
        // every block the bot placed is its own (diggable, see `safety::dig_refusal`)
        let placed = self.state.placed.iter().filter(|&&c| self.still_placed(c));
        let own = placed.chain(stations).chain(chests).map(|&c| at(c)).collect();
        Rules { own, areas: self.protected.clone(), within: self.within.clone(), anywhere: self.anywhere }
    }

    /// Whether the block the bot placed at `c` is still there (or not loaded: the record stays).
    fn still_placed(&self, c: (i32, i32, i32)) -> bool {
        // a torch or a flower is passable too: only air means the bot's block is gone
        self.body.block(at(c)).is_none_or(|b| !matches!(b, "air" | "cave_air" | "void_air"))
    }

    /// Place `item` at `p` as the bot's own block: the placement is recorded (see `record_placed`).
    pub(super) fn place_own(&mut self, item: &str, p: BlockPos) -> Res<()> {
        self.body.place_at(item, p)?;
        self.record_placed((p.x, p.y, p.z));
        Ok(())
    }

    /// Copy the blocks the body placed itself into the bot's record (each one is its own).
    pub(super) fn sync_placed(&mut self) {
        for p in self.body.placed_cells() {
            self.record_placed((p.x, p.y, p.z));
        }
    }

    /// Record a block the bot placed (bounded: at most [`MAX_PLACED`] records in the state file).
    pub(super) fn record_placed(&mut self, c: (i32, i32, i32)) {
        if self.state.placed.len() < MAX_PLACED || self.state.placed.contains(&c) {
            self.state.placed.insert(c);
        } else if !self.placed_full_noted {
            self.placed_full_noted = true;
            self.say(format!("placed records full ({MAX_PLACED}): newer placements are not recorded"));
        }
    }

    /// Forget placed records whose block is gone, so that what is put there later is not taken for it.
    fn expire_placed(&mut self) {
        let gone: Vec<_> = self.state.placed.iter().copied().filter(|&c| !self.still_placed(c)).collect();
        for c in gone {
            self.state.placed.remove(&c);
        }
    }

    pub fn forget_placed(&mut self, p: BlockPos) {
        self.state.placed.remove(&(p.x, p.y, p.z));
    }

    pub fn scaffold_item(&self) -> Option<&'static str> {
        let inv = self.body.carried();
        SCAFFOLD.into_iter().find(|s| inv.items.get(*s).is_some_and(|n| *n > 0))
    }

    /// Whether a wait (hunt, walk, craft, smelt) has made no progress for [`Run::no_progress_limit`]:
    /// progress is a step taken or the count of its item changed. Then the wait says which it was
    /// and gives up (a soft failure), so the runner moves on. Progress restarts the clock.
    pub(super) fn stalled(&mut self, watch: &mut Progress, cell: crate::nav::Cell, count: u32, what: &str) -> bool {
        if watch.cell != cell || watch.count != count {
            *watch = Progress { at: Instant::now(), cell, count };
            return false;
        }
        if watch.at.elapsed() <= self.no_progress_limit {
            return false;
        }
        let secs = self.no_progress_limit.as_secs();
        self.say(format!("{what}: no item gained and no step taken for {secs} s: moving on"));
        self.stall_dump(&format!("{what}: no progress for {secs} s"), watch.cell, &[]);
        true
    }

    /// Stall capture (live R26 question: what does the planner see when it stalls). With
    /// `MCBOT_STALL_DIR` set, writes stall-<ms>.txt: the bot's view of the blocks in a 7x7x7 cube
    /// around the bot and around the nearest of `look_for`, the position `before` (last progress)
    /// and now, and the server corrections so far. Built on the Body methods only, so every body
    /// (fighter, hands, mock) gets it.
    pub(super) fn stall_dump(&self, note: &str, before: crate::nav::Cell, look_for: &[&str]) {
        use std::fmt::Write as _;
        use crate::world::BlockPos;
        let Ok(dir) = std::env::var("MCBOT_STALL_DIR") else { return };
        let now = self.body.feet();
        let view = |c: crate::nav::Cell, dx: i32, dy: i32, dz: i32| self.body.block(BlockPos::new(c.0 + dx, c.1 + dy, c.2 + dz));
        // the nearest block of `look_for` in the cube
        let mut target: Option<crate::nav::Cell> = None;
        let mut best = i32::MAX;
        for dy in -3i32..=3 {
            for dz in -3i32..=3 {
                for dx in -3i32..=3 {
                    let d = dx.abs() + dy.abs() + dz.abs();
                    if d < best && view(now, dx, dy, dz).is_some_and(|n| look_for.contains(&n)) {
                        best = d;
                        target = Some((now.0 + dx, now.1 + dy, now.2 + dz));
                    }
                }
            }
        }
        let mut out = String::new();
        let _ = writeln!(out, "note: {note}");
        let _ = writeln!(out, "before (last progress) cell: {before:?}");
        let _ = writeln!(out, "now cell: {now:?}, server corrections so far: {}", self.body.corrections());
        let target_name = target.and_then(|t| view(t, 0, 0, 0)).unwrap_or("none");
        let _ = writeln!(out, "nearest wanted block: {target:?} ({target_name})");
        for (label, c) in [("around the bot", Some(now)), ("around the target", target)] {
            let Some(c) = c else { continue };
            let _ = writeln!(out, "== 7x7x7 {label} {c:?} (rows z, columns x from -3 to +3, top y first)");
            for dy in (-3..=3).rev() {
                let _ = writeln!(out, "y={}:", c.1 + dy);
                for dz in -3..=3 {
                    let row: Vec<&str> = (-3..=3).map(|dx| view(c, dx, dy, dz).unwrap_or("?")).collect();
                    let _ = writeln!(out, "  z={:<4} {}", c.2 + dz, row.join(" "));
                }
            }
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(std::path::Path::new(&dir).join(format!("stall-{stamp}.txt")), out);
    }

    /// Every [`BEAT`]: where the bot is, how it is, what it carries and what it is doing. Called
    /// from every step and every planning round, so a line comes at least every 30 seconds.
    pub(super) fn heartbeat(&mut self) {
        let now = Instant::now();
        if self.last_beat.is_some_and(|t| now < t + crate::tick::game_wait(BEAT)) {
            return;
        }
        self.last_beat = Some(now);
        let inv = self.body.carried();
        let key = ["log", "planks", "cobblestone", "coal", "raw_iron", "iron_ingot", "bread", "beef", "porkchop", "diamond", "sword", "mutton", "chicken", "rabbit"];
        let items: Vec<String> = inv.items.iter()
            .filter(|(k, _)| key.iter().any(|w| k.contains(w)))
            .map(|(k, n)| format!("{k}:{n}")).collect();
        let tools: Vec<&str> = inv.tools.iter().map(|t| t.0.as_str()).collect();
        let (x, y, z) = self.body.feet();
        let line = format!(
            "status: at {x} {y} {z}, health {:.0}, food {}, task {}, items [{}], tools [{}], sealed idle {:.0} s work {:.0} s",
            self.body.health(), self.body.food(), self.task_label, items.join(" "), tools.join(" "),
            self.sealed_idle_secs, self.sealed_work_secs
        );
        self.say(line);
    }

    /// Between moves: stop in time, let the guard act, eat. `true`: re-plan the way.
    pub fn upkeep(&mut self) -> Res<bool> {
        self.sync_placed();
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(Fail::Lost("time limit reached".into()));
        }
        self.expire_placed();
        if !self.underground() {
            self.surface = Some(self.body.feet());
        }
        self.heartbeat();
        let moved = self.guard.watch(&mut self.body)?;
        if let Some(note) = self.guard.take_note() {
            self.say(note);
        }
        // the night comes first, also inside a long walk or hunt of the early order (the check made
        // between rounds never comes during one); not re-entered from the shelter's own steps
        if self.prepare && !self.in_night && self.body.dimension() == Some(crate::survival::nether::dimension::Dim::Overworld) {
            self.in_night = true;
            let night = self.mind_night();
            self.in_night = false;
            night?;
        }
        let feet = self.body.feet();
        let meal = super::foodplan::eat_policy(
            self.body.health(),
            self.body.food(),
            false,
            self.body.armor_points(),
            self.body.hostiles_near(feet, 8.0) > 0,
            true,
        );
        if meal == super::foodplan::Meal::Eat && self.guard.allows_eating() {
            match self.body.eat() {
                Ok(()) | Err(Fail::Soft(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(moved)
    }
}

/// The no-progress limit of every wait (gathering, hunting, walking, crafting and smelting): a
/// wait that makes no step and gains nothing for this long gives up and says why.
pub const NO_PROGRESS_LIMIT: Duration = Duration::from_secs(90);

/// The progress mark of one wait: when it last changed, and what it stood on and carried then.
#[derive(Debug, Clone)]
pub struct Progress {
    pub(super) at: Instant,
    pub(super) cell: crate::nav::Cell,
    pub(super) count: u32,
}

impl Progress {
    pub fn new(cell: crate::nav::Cell, count: u32) -> Self {
        Progress { at: Instant::now(), cell, count }
    }
}
