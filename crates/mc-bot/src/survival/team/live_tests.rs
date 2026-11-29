//! The bot loop with fakes, the combat reporter, and one run over a real local socket.

use super::board::TaskKind;
use super::coop::GuardOrder;
use super::coord::Coordinator;
use super::hook::{Reporter, Seen};
use super::remote::RemoteView;
use super::runner::{Duties, Link, Runner, Step};
use super::tcp::{bind_local, connect_local, serve_loop, Server};
use super::view::{TeamView, Threat};
use super::{Caps, Pos, Role, TaskId};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Default)]
struct FakeLink {
    role: Option<Role>,
    order: Option<GuardOrder>,
    respond: Option<(u32, Pos)>,
    shelter: bool,
    tasks: Vec<(TaskId, Pos)>,
    log: Vec<String>,
    help_ok: bool,
}

impl TeamView for FakeLink {
    fn nearest_threats(&self, _: Pos, _: i32, _: usize) -> Vec<Threat> {
        Vec::new()
    }
    fn report_threat(&mut self, kind: &str, pos: Pos, threat: u8) {
        self.log.push(format!("seen {kind} {pos:?} {threat}"));
    }
    fn call_for_help(&mut self, _: Pos, severity: u8) -> bool {
        self.log.push(format!("help {severity}"));
        self.help_ok
    }
    fn help_over(&mut self) {
        self.log.push("over".into());
    }
    fn my_role(&self) -> Option<Role> {
        self.role
    }
    fn my_order(&self) -> Option<GuardOrder> {
        self.order
    }
}

impl Link for FakeLink {
    fn beat(&mut self, _: Caps) {
        self.log.push("beat".into());
    }
    fn claim(&mut self) -> Option<(TaskId, Pos)> {
        self.tasks.pop()
    }
    fn finish(&mut self, task: TaskId, ok: bool) {
        self.log.push(format!("finish {task} {ok}"));
    }
    fn gain(&mut self, item: &str, n: i64) {
        self.log.push(format!("gain {item} {n}"));
    }
    fn respond(&self) -> Option<(u32, Pos)> {
        self.respond
    }
    fn shelter(&self) -> bool {
        self.shelter
    }
}

#[derive(Default)]
struct FakeDuties {
    did: Vec<String>,
    carried: BTreeMap<String, i64>,
    pick_up: i64,
    fail: bool,
}

impl Duties for FakeDuties {
    fn caps(&mut self) -> Caps {
        Caps::default()
    }
    fn carried(&mut self) -> BTreeMap<String, i64> {
        self.carried.clone()
    }
    fn gather(&mut self, at: Pos) -> Result<(), String> {
        self.did.push(format!("gather {at:?}"));
        *self.carried.entry("oak_log".into()).or_default() += self.pick_up;
        if self.fail { Err("no tree".into()) } else { Ok(()) }
    }
    fn build(&mut self, at: Pos) -> Result<(), String> {
        self.did.push(format!("build {at:?}"));
        Ok(())
    }
    fn guard(&mut self, order: Option<GuardOrder>) -> Result<(), String> {
        self.did.push(format!("guard {order:?}"));
        Ok(())
    }
    fn respond(&mut self, at: Pos) -> Result<(), String> {
        self.did.push(format!("respond {at:?}"));
        Ok(())
    }
    fn shelter(&mut self) -> Result<(), String> {
        self.did.push("shelter".into());
        Ok(())
    }
    fn idle(&mut self) {
        self.did.push("idle".into());
    }
}

fn runner(link: FakeLink) -> Runner<FakeLink, FakeDuties> {
    Runner::new(link, FakeDuties { pick_up: 4, ..Default::default() })
}

#[test]
fn a_gatherer_claims_gathers_reports_gains_and_finishes() {
    let mut r = runner(FakeLink { role: Some(Role::Gatherer), tasks: vec![(7, (1, 2, 3))], ..Default::default() });
    assert_eq!(r.step(), Step::Worked { task: 7, ok: true });
    assert_eq!(r.duties.did, ["gather (1, 2, 3)"]);
    assert_eq!(r.link.log, ["beat", "gain oak_log 4", "finish 7 true"]);
    assert_eq!(r.step(), Step::Idle, "nothing left to claim");
}

#[test]
fn a_failed_slice_fails_the_task_and_a_builder_builds() {
    let mut r = runner(FakeLink { role: Some(Role::Gatherer), tasks: vec![(1, (0, 0, 0))], ..Default::default() });
    r.duties.fail = true;
    assert_eq!(r.step(), Step::Worked { task: 1, ok: false });
    let mut b = runner(FakeLink { role: Some(Role::Builder), tasks: vec![(2, (5, 5, 5))], ..Default::default() });
    b.step();
    assert_eq!(b.duties.did, ["build (5, 5, 5)"]);
}

#[test]
fn help_calls_and_shelter_come_before_the_role() {
    let mut r = runner(FakeLink { role: Some(Role::Guard), respond: Some((3, (9, 9, 9))), shelter: true, ..Default::default() });
    assert_eq!(r.step(), Step::Responded);
    r.link.respond = None;
    assert_eq!(r.step(), Step::Sheltered);
    r.link.shelter = false;
    r.link.order = Some(GuardOrder::Escort(4));
    assert_eq!(r.step(), Step::Guarded);
    assert_eq!(r.duties.did, ["respond (9, 9, 9)", "shelter", "guard Some(Escort(4))"]);
}

#[test]
fn no_role_means_idle_and_no_claim() {
    let mut r = runner(FakeLink { tasks: vec![(1, (0, 0, 0))], ..Default::default() });
    assert_eq!(r.step(), Step::Idle);
    assert_eq!(r.link.tasks.len(), 1);
}

fn mob(kind: &str, threat: u8) -> Seen {
    Seen { kind: kind.into(), pos: (1, 64, 1), threat }
}

#[test]
fn sightings_are_rate_limited_and_help_is_called_once_then_over() {
    let mut rep = Reporter::new(20);
    let mut v = FakeLink { help_ok: true, ..Default::default() };
    let me = (0, 64, 0);
    rep.update(&mut v, 0, me, 20.0, &[mob("zombie", 3)]);
    rep.update(&mut v, 5, me, 20.0, &[mob("zombie", 3)]);
    assert_eq!(v.log, ["seen zombie (1, 64, 1) 3"], "healthy, one mob, reported once");
    rep.update(&mut v, 25, me, 6.0, &[mob("zombie", 3), mob("creeper", 8)]);
    rep.update(&mut v, 26, me, 5.0, &[mob("zombie", 3)]);
    let helps = v.log.iter().filter(|l| l.starts_with("help")).count();
    assert_eq!(helps, 1);
    assert!(v.log.contains(&"help 8".to_string()));
    rep.update(&mut v, 90, me, 5.0, &[]);
    assert_eq!(v.log.last().unwrap(), "over");
    rep.update(&mut v, 91, me, 5.0, &[]);
    assert_eq!(v.log.iter().filter(|l| *l == "over").count(), 1);
}

#[test]
fn a_refused_call_is_retried_only_after_the_pause() {
    let mut rep = Reporter::new(20);
    let mut v = FakeLink::default();
    let crowd = [mob("zombie", 3), mob("zombie", 3), mob("spider", 4)];
    for t in [0, 1, 19, 20] {
        rep.update(&mut v, t, (0, 0, 0), 20.0, &crowd);
    }
    assert_eq!(v.log.iter().filter(|l| l.starts_with("help")).count(), 2);
}

#[test]
fn a_real_socket_bot_gets_a_task_and_its_gain_reaches_the_ledger() {
    let mut coord = Coordinator::new(None);
    coord.board.post(TaskKind::Gather, Role::Gatherer, 5, (10, 64, 10), "logs");
    let mut server = Server::new(bind_local(0).unwrap());
    let port = server.port().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let h = std::thread::spawn(move || {
        serve_loop(&mut coord, &mut server, &flag, 10).unwrap();
        coord
    });
    let mut view = RemoteView::new(connect_local(port).unwrap(), 1, Duration::from_secs(3));
    view.hello(Caps::default());
    let mut r = Runner::new(view, FakeDuties { pick_up: 3, ..Default::default() });
    let mut got = r.step();
    for _ in 0..50 {
        if matches!(got, Step::Worked { .. }) {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
        got = r.step();
    }
    assert!(matches!(got, Step::Worked { ok: true, .. }), "got {got:?} as {:?}", r.link.my_role());
    stop.store(true, Ordering::Relaxed);
    let coord = h.join().unwrap();
    assert_eq!(coord.ledger.carried_by(1, "oak_log"), 3);
    assert!(coord.board.all_finished());
}
