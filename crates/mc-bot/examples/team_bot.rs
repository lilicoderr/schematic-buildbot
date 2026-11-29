//! One team bot: joins the practice server (127.0.0.1:25569 only), joins the coordinator and
//! does what the team asks. Usage: `cargo run --example team_bot -- 127.0.0.1:25569
//! <coordinator port> <name> --id N [--want item=n] [--plan blueprint] [--gather-area x1,z1,x2,z2]
//! [--minutes N]`. Not live-verified; see docs/TEAM.md.

use mc_bot::survival::build::prepare::{prepare, Prepared};
use mc_bot::survival::build::run::{run as build_run, Config};
use mc_bot::survival::combat::fighter::Fighter;
use mc_bot::survival::run::fight::CombatGuard;
use mc_bot::survival::run::protect::Area;
use mc_bot::survival::run::state::{identity, State};
use mc_bot::survival::run::{Guard, Outcome, Run};
use mc_bot::survival::team::cli::parse_bot;
use mc_bot::survival::team::coop::GuardOrder;
use mc_bot::survival::team::hook::Reporter;
use mc_bot::survival::team::remote::RemoteView;
use mc_bot::survival::team::runner::{Duties, Runner};
use mc_bot::survival::team::tcp::connect_local;
use mc_bot::survival::team::{Caps, Pos};
use mc_bot::world::BlockPos;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_millis(80);
/// One gather slice, so the heartbeat keeps going.
const SLICE: Duration = Duration::from_secs(90);

struct Live {
    run: Run<Fighter>,
    guard: CombatGuard,
    wanted: BTreeMap<String, u32>,
    plan: Option<String>,
    area: Option<Area>,
    end: Instant,
}

impl Live {
    fn fighter(&mut self) -> &mut Fighter {
        &mut self.run.body
    }

    /// Stand ready: let combat act if a mob is near, otherwise hold still for a moment.
    fn hold(&mut self) -> Result<(), String> {
        let f = &mut self.run.body;
        for _ in 0..20 {
            if self.guard.watch(f).map_err(|e| format!("{e:?}"))? {
                return Ok(());
            }
            f.hold().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn go_to(&mut self, at: Pos, near: i32) -> Result<(), String> {
        self.run.travel_to(at.0, at.2, near).map_err(|e| format!("{e:?}"))
    }
}

impl Duties for Live {
    fn caps(&mut self) -> Caps {
        let h = &self.run.body.hands;
        let inv = h.inv_summary();
        let has = |suffix: &str| inv.keys().any(|k| k.ends_with(suffix));
        let f = h.client.feet;
        let armor = inv.keys().filter(|k| ["_helmet", "_chestplate", "_leggings", "_boots"].iter().any(|s| k.ends_with(s))).count() as u8;
        Caps {
            pos: (f.x.floor() as i32, f.y.floor() as i32, f.z.floor() as i32),
            health: h.vitals.health,
            food: h.vitals.food.clamp(0, 20) as u8,
            armor: armor * 2,
            sword: has("_sword"),
            bow: has("bow"),
            pickaxe: has("_pickaxe"),
            axe: has("_axe"),
            hoe: has("_hoe"),
        }
    }

    fn carried(&mut self) -> BTreeMap<String, i64> {
        self.run.body.hands.inv_summary().into_iter().map(|(k, v)| (k, i64::from(v))).collect()
    }

    fn gather(&mut self, _at: Pos) -> Result<(), String> {
        // refuse to dig without an explicit area, like `build-bot survival`
        let Some(area) = self.area else { return Err("no --gather-area: not digging".into()) };
        if self.wanted.is_empty() {
            return Err("no --want list".into());
        }
        self.run.within = Some(vec![area]);
        self.run.deadline = Some((Instant::now() + SLICE).min(self.end));
        match self.run.run(&self.wanted.clone()) {
            Outcome::Done | Outcome::NeedsPerson(_) | Outcome::Interrupted(_) => Ok(()),
            Outcome::Stuck(why) | Outcome::NotImplemented(why) => Err(why),
        }
    }

    fn build(&mut self, at: Pos) -> Result<(), String> {
        let Some(src) = self.plan.clone() else { return Err("no --plan".into()) };
        let version = mc_bot::version::DEFAULT;
        let schem = mc_bot::fetch::fetch(&src).and_then(|b| mc_bot::fetch::parse(&b))?;
        let plan = mc_bot::slice::slice_survival(&schem, at, version.protocol)?;
        let hands = &mut self.fighter().hands;
        let ready = match prepare(hands, &plan, &[], None, None).map_err(|e| e.to_string())? {
            Prepared::Ready(r) => r,
            Prepared::Short(list) => return Err(format!("short of {} materials", list.len())),
        };
        let config = Config { chests: Vec::<BlockPos>::new(), state_file: None };
        let report = build_run(hands, &plan, &ready, &config, &mut |m| println!("{m}")).map_err(|e| e.to_string())?;
        report.stopped.map_or(Ok(()), Err)
    }

    fn guard(&mut self, order: Option<GuardOrder>) -> Result<(), String> {
        // only an interception walks; escorting holds near where the bot stands
        if let Some(GuardOrder::Intercept(p)) = order {
            self.go_to(p, 6)?;
        }
        self.hold()
    }

    fn respond(&mut self, at: Pos) -> Result<(), String> {
        self.go_to(at, 6)?;
        self.hold()
    }

    fn shelter(&mut self) -> Result<(), String> {
        self.hold()
    }

    fn idle(&mut self) {
        let _ = self.hold();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (addr, a) = parse_bot(&args).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    mc_bot::version::set_active(mc_bot::version::DEFAULT);
    mc_bot::guard::lower_priority();
    let die = |what: &str, e: &dyn std::fmt::Display| -> ! {
        eprintln!("{what}: {e}");
        std::process::exit(1);
    };
    let mut fighter = Fighter::join(&addr, "127.0.0.1", 25569, &a.name).unwrap_or_else(|e| die("cannot join", &e));
    // a second connection for combat's reports, so a slow answer never stalls the heartbeat
    let combat = connect_local(a.coord_port).unwrap_or_else(|e| die("coordinator unreachable", &e));
    fighter.team = Some((Box::new(RemoteView::new(combat, a.id, WAIT)), Reporter::new(20)));
    let wanted: BTreeMap<String, u32> = a.wanted.iter().cloned().collect();
    let state_path = format!("team-{}.state", a.name);
    let mut state = State::load(state_path.clone().into()).unwrap_or_else(|e| die("state file", &e));
    if !state.bind(&identity(&addr, &wanted)) {
        die("state file", &format!("{state_path} belongs to another job; delete it"));
    }
    let mut run = Run::new(fighter, state);
    run.guard = Box::new(CombatGuard::default());
    let end = Instant::now() + Duration::from_secs(a.minutes * 60);
    let area = a.gather_area.map(|(x1, z1, x2, z2)| Area::new((x1, z1), (x2, z2)));
    let name = a.name.clone();
    run.log = Box::new(move |l| println!("[{name}] {l}"));
    let mut live = Live { run, guard: CombatGuard::default(), wanted, plan: a.plan, area, end };
    let caps = live.caps();
    let mut view = RemoteView::new(connect_local(a.coord_port).unwrap_or_else(|e| die("coordinator unreachable", &e)), a.id, WAIT);
    view.hello(caps);
    println!("[{}] joined team as id {}, role {:?}", a.name, a.id, mc_bot::survival::team::view::TeamView::my_role(&view));
    let mut runner = Runner::new(view, live);
    let stop_at = end;
    runner.run(|| Instant::now() >= stop_at);
    println!("[{}] time is up, leaving", a.name);
}
