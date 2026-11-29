//! The message protocol between bots and the coordinator: typed messages and a one-line text
//! encoding (so any byte pipe can carry them, see `transport`).

use super::coop::GuardOrder;
use super::view::Threat;
use super::{BotId, Caps, Pos, Role, TaskId};

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Hello { bot: BotId, caps: Caps },
    Beat { bot: BotId, caps: Caps },
    Claim { bot: BotId },
    Renew { bot: BotId, task: TaskId },
    Done { bot: BotId, task: TaskId },
    Fail { bot: BotId, task: TaskId },
    Seen { bot: BotId, kind: String, pos: Pos, threat: u8 },
    Help { bot: BotId, pos: Pos, severity: u8 },
    HelpOver { bot: BotId },
    Gain { bot: BotId, item: String, n: i64 },
    Drop { bot: BotId, item: String, n: i64 },
    Take { bot: BotId, item: String, n: i64 },
    Bye { bot: BotId },
    /// Ask for the known threats within `r` blocks of `pos`.
    Query { bot: BotId, pos: Pos, r: i32 },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Role { role: Role, shelter: bool },
    Task { id: TaskId, pos: Pos },
    NoTask,
    Order(GuardOrder),
    Respond { req: u32, pos: Pos },
    Ok,
    Denied(String),
    Threats(Vec<Threat>),
}

fn pos_s(p: Pos) -> String {
    format!("{},{},{}", p.0, p.1, p.2)
}

fn pos_p(s: &str) -> Option<Pos> {
    let mut it = s.split(',').map(|x| x.parse::<i32>().ok());
    let p = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(p)
}

fn caps_s(c: &Caps) -> String {
    let f: String = [c.sword, c.bow, c.pickaxe, c.axe, c.hoe].iter().map(|b| if *b { '1' } else { '0' }).collect();
    format!("{} {} {} {} {}", pos_s(c.pos), c.health, c.food, c.armor, f)
}

fn caps_p(w: &[&str]) -> Option<Caps> {
    let f: Vec<bool> = w.get(4)?.chars().map(|c| c == '1').collect();
    if f.len() != 5 {
        return None;
    }
    Some(Caps {
        pos: pos_p(w[0])?,
        health: w[1].parse().ok()?,
        food: w[2].parse().ok()?,
        armor: w[3].parse().ok()?,
        sword: f[0],
        bow: f[1],
        pickaxe: f[2],
        axe: f[3],
        hoe: f[4],
    })
}

impl Msg {
    pub fn encode(&self) -> String {
        match self {
            Msg::Hello { bot, caps } => format!("HELLO {bot} {}", caps_s(caps)),
            Msg::Beat { bot, caps } => format!("BEAT {bot} {}", caps_s(caps)),
            Msg::Claim { bot } => format!("CLAIM {bot}"),
            Msg::Renew { bot, task } => format!("RENEW {bot} {task}"),
            Msg::Done { bot, task } => format!("DONE {bot} {task}"),
            Msg::Fail { bot, task } => format!("FAIL {bot} {task}"),
            Msg::Seen { bot, kind, pos, threat } => format!("SEEN {bot} {kind} {} {threat}", pos_s(*pos)),
            Msg::Help { bot, pos, severity } => format!("HELP {bot} {} {severity}", pos_s(*pos)),
            Msg::HelpOver { bot } => format!("HELPOVER {bot}"),
            Msg::Gain { bot, item, n } => format!("GAIN {bot} {item} {n}"),
            Msg::Drop { bot, item, n } => format!("DROP {bot} {item} {n}"),
            Msg::Take { bot, item, n } => format!("TAKE {bot} {item} {n}"),
            Msg::Bye { bot } => format!("BYE {bot}"),
            Msg::Query { bot, pos, r } => format!("QUERY {bot} {} {r}", pos_s(*pos)),
        }
    }

    pub fn decode(line: &str) -> Option<Msg> {
        let w: Vec<&str> = line.split_whitespace().collect();
        let bot: BotId = w.get(1)?.parse().ok()?;
        let task = || w.get(2)?.parse::<TaskId>().ok();
        let n = || w.get(3)?.parse::<i64>().ok();
        let word = |i: usize| w.get(i).map(|s| s.to_string());
        Some(match (*w.first()?, w.len()) {
            ("HELLO", 7) => Msg::Hello { bot, caps: caps_p(&w[2..])? },
            ("BEAT", 7) => Msg::Beat { bot, caps: caps_p(&w[2..])? },
            ("CLAIM", 2) => Msg::Claim { bot },
            ("RENEW", 3) => Msg::Renew { bot, task: task()? },
            ("DONE", 3) => Msg::Done { bot, task: task()? },
            ("FAIL", 3) => Msg::Fail { bot, task: task()? },
            ("SEEN", 5) => Msg::Seen { bot, kind: word(2)?, pos: pos_p(w[3])?, threat: w[4].parse().ok()? },
            ("HELP", 4) => Msg::Help { bot, pos: pos_p(w[2])?, severity: w[3].parse().ok()? },
            ("HELPOVER", 2) => Msg::HelpOver { bot },
            ("GAIN", 4) => Msg::Gain { bot, item: word(2)?, n: n()? },
            ("DROP", 4) => Msg::Drop { bot, item: word(2)?, n: n()? },
            ("TAKE", 4) => Msg::Take { bot, item: word(2)?, n: n()? },
            ("BYE", 2) => Msg::Bye { bot },
            ("QUERY", 4) => Msg::Query { bot, pos: pos_p(w[2])?, r: w[3].parse().ok()? },
            _ => return None,
        })
    }

    pub fn bot(&self) -> BotId {
        match self {
            Msg::Hello { bot, .. }
            | Msg::Beat { bot, .. }
            | Msg::Claim { bot }
            | Msg::Renew { bot, .. }
            | Msg::Done { bot, .. }
            | Msg::Fail { bot, .. }
            | Msg::Seen { bot, .. }
            | Msg::Help { bot, .. }
            | Msg::HelpOver { bot }
            | Msg::Gain { bot, .. }
            | Msg::Drop { bot, .. }
            | Msg::Take { bot, .. }
            | Msg::Query { bot, .. }
            | Msg::Bye { bot } => *bot,
        }
    }
}

impl Reply {
    pub fn encode(&self) -> String {
        match self {
            Reply::Role { role, shelter } => format!("ROLE {} {}", role.name(), if *shelter { "shelter" } else { "work" }),
            Reply::Task { id, pos } => format!("TASK {id} {}", pos_s(*pos)),
            Reply::NoTask => "NOTASK".to_string(),
            Reply::Order(GuardOrder::Escort(b)) => format!("ORDER escort {b}"),
            Reply::Order(GuardOrder::Intercept(p)) => format!("ORDER intercept {}", pos_s(*p)),
            Reply::Order(GuardOrder::Patrol) => "ORDER patrol".to_string(),
            Reply::Respond { req, pos } => format!("RESPOND {req} {}", pos_s(*pos)),
            Reply::Ok => "OK".to_string(),
            Reply::Denied(why) => format!("DENIED {why}"),
            Reply::Threats(v) => {
                let items: Vec<String> = v.iter().map(|t| format!("{}:{}:{}", t.kind, pos_s(t.pos), t.threat)).collect();
                format!("THREATS {}", items.join(" ")).trim_end().to_string()
            }
        }
    }

    pub fn decode(line: &str) -> Option<Reply> {
        let w: Vec<&str> = line.split_whitespace().collect();
        Some(match (*w.first()?, w.len()) {
            ("ROLE", 3) => Reply::Role { role: Role::parse(w[1])?, shelter: w[2] == "shelter" },
            ("TASK", 3) => Reply::Task { id: w[1].parse().ok()?, pos: pos_p(w[2])? },
            ("NOTASK", 1) => Reply::NoTask,
            ("ORDER", 3) if w[1] == "escort" => Reply::Order(GuardOrder::Escort(w[2].parse().ok()?)),
            ("ORDER", 3) if w[1] == "intercept" => Reply::Order(GuardOrder::Intercept(pos_p(w[2])?)),
            ("ORDER", 2) if w[1] == "patrol" => Reply::Order(GuardOrder::Patrol),
            ("RESPOND", 3) => Reply::Respond { req: w[1].parse().ok()?, pos: pos_p(w[2])? },
            ("OK", 1) => Reply::Ok,
            ("THREATS", _) => {
                let mut v = Vec::new();
                for item in &w[1..] {
                    let mut it = item.split(':');
                    v.push(Threat { kind: it.next()?.to_string(), pos: pos_p(it.next()?)?, threat: it.next()?.parse().ok()? });
                }
                Reply::Threats(v)
            }
            ("DENIED", _) => Reply::Denied(w[1..].join(" ")),
            _ => return None,
        })
    }
}
