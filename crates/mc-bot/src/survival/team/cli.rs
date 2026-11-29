//! Argument parsing for the two team programs (`team_coordinator`, `team_bot`), kept here so
//! the rules (local only, never the game ports) are tested.

use super::board::TaskKind;
use super::tcp::parse_port;
use super::{BotId, Pos, Role};

/// The only Minecraft server the team programs join.
pub const PRACTICE_ADDR: &str = "127.0.0.1:25569";

#[derive(Debug, PartialEq)]
pub struct CoordArgs {
    pub port: u16,
    pub tick_ms: u64,
    pub tasks: Vec<(TaskKind, Role, Pos, String)>,
    pub needs: Vec<(String, i64)>,
}

pub fn parse_pos(s: &str) -> Result<Pos, String> {
    let n: Vec<i32> = s.split(',').map(|v| v.trim().parse().map_err(|_| format!("not a position: {s}"))).collect::<Result<_, _>>()?;
    match n[..] {
        [x, y, z] => Ok((x, y, z)),
        _ => Err(format!("not a position: {s}")),
    }
}

fn split_label(v: &str) -> (&str, String) {
    let (p, l) = v.split_once(':').unwrap_or((v, ""));
    (p, l.to_string())
}

/// `team_coordinator <port> [--tick-ms N] [--gather x,y,z[:label]] [--build x,y,z[:label]] [--need item=n]`
pub fn parse_coordinator(args: &[String]) -> Result<CoordArgs, String> {
    let mut out = CoordArgs { port: 0, tick_ms: 100, tasks: Vec::new(), needs: Vec::new() };
    let mut it = args.iter();
    let mut port = None;
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--tick-ms" => out.tick_ms = value()?.parse().map_err(|_| "bad --tick-ms".to_string())?,
            "--gather" | "--build" => {
                let v = value()?;
                let (p, label) = split_label(&v);
                let (kind, role) = if a == "--gather" { (TaskKind::Gather, Role::Gatherer) } else { (TaskKind::Build, Role::Builder) };
                out.tasks.push((kind, role, parse_pos(p)?, label));
            }
            "--need" => {
                let v = value()?;
                let (item, n) = v.split_once('=').ok_or("--need item=n")?;
                out.needs.push((item.to_string(), n.parse().map_err(|_| "bad --need count".to_string())?));
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            p => port = Some(parse_port(p).map_err(|e| e.to_string())?),
        }
    }
    out.port = port.ok_or("usage: team_coordinator <port> [options]")?;
    Ok(out)
}

#[derive(Debug, PartialEq)]
pub struct BotArgs {
    pub coord_port: u16,
    pub id: BotId,
    pub name: String,
    pub wanted: Vec<(String, u32)>,
    pub plan: Option<String>,
    pub gather_area: Option<(i32, i32, i32, i32)>,
    pub minutes: u64,
}

/// The Minecraft address must be the practice server on this machine.
pub fn check_mc_addr(addr: &str) -> Result<(String, u16), String> {
    if addr != PRACTICE_ADDR {
        return Err(format!("the team bots join only {PRACTICE_ADDR}, not {addr}"));
    }
    Ok(("127.0.0.1".to_string(), 25569))
}

/// `team_bot <127.0.0.1:25569> <coordinator port> <name> --id N [--want item=n] [--plan file]
/// [--gather-area x1,z1,x2,z2] [--minutes N]`
pub fn parse_bot(args: &[String]) -> Result<(String, BotArgs), String> {
    let (mut pos, mut id, mut wanted, mut plan, mut area, mut minutes) = (Vec::new(), None, Vec::new(), None, None, 60);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--id" => id = Some(value()?.parse::<BotId>().map_err(|_| "bad --id".to_string())?),
            "--want" => {
                let v = value()?;
                let (item, n) = v.split_once('=').unwrap_or((&v, "1"));
                wanted.push((item.to_string(), n.parse().map_err(|_| "bad --want count".to_string())?));
            }
            "--plan" => plan = Some(value()?),
            "--minutes" => minutes = value()?.parse().map_err(|_| "bad --minutes".to_string())?,
            "--gather-area" => {
                let v = value()?;
                let n: Vec<i32> = v.split(',').map(|x| x.trim().parse().map_err(|_| format!("bad area {v}"))).collect::<Result<_, _>>()?;
                area = match n[..] {
                    [a, b, c, d] => Some((a, b, c, d)),
                    _ => return Err(format!("bad area {v}")),
                };
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            p => pos.push(p.to_string()),
        }
    }
    let [addr, port, name] = &pos[..] else { return Err("usage: team_bot 127.0.0.1:25569 <coordinator port> <name> --id N".into()) };
    check_mc_addr(addr)?;
    let coord_port = parse_port(port).map_err(|e| e.to_string())?;
    let id = id.ok_or("--id is required")?;
    Ok((addr.clone(), BotArgs { coord_port, id, name: name.clone(), wanted, plan, gather_area: area, minutes }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn coordinator_args_and_the_forbidden_ports() {
        let a = parse_coordinator(&v("40100 --gather 1,64,2:logs --build 5,64,5 --need oak_log=16 --tick-ms 50")).unwrap();
        assert_eq!((a.port, a.tick_ms), (40100, 50));
        assert_eq!(a.tasks.len(), 2);
        assert_eq!(a.tasks[0], (TaskKind::Gather, Role::Gatherer, (1, 64, 2), "logs".to_string()));
        assert_eq!(a.needs, [("oak_log".to_string(), 16)]);
        assert!(parse_coordinator(&v("25565")).is_err());
        assert!(parse_coordinator(&v("25575")).is_err());
        assert!(parse_coordinator(&v("--gather 1,2,3")).is_err(), "port missing");
        assert!(parse_coordinator(&v("40100 --gather 1,2")).is_err());
    }

    #[test]
    fn bots_join_only_the_practice_server() {
        let ok = parse_bot(&v("127.0.0.1:25569 40100 Alice --id 3 --want oak_log=8 --minutes 5 --gather-area 0,0,50,50")).unwrap().1;
        assert_eq!((ok.id, ok.coord_port, ok.minutes), (3, 40100, 5));
        assert_eq!(ok.wanted, [("oak_log".to_string(), 8)]);
        assert_eq!(ok.gather_area, Some((0, 0, 50, 50)));
        for bad in ["127.0.0.1:25565", "127.0.0.1:25575", "example.com:25569", "192.168.0.2:25569", "localhost:25569"] {
            assert!(parse_bot(&v(&format!("{bad} 40100 A --id 1"))).is_err(), "{bad}");
        }
        assert!(parse_bot(&v("127.0.0.1:25569 25565 A --id 1")).is_err(), "coordinator on a game port");
        assert!(parse_bot(&v("127.0.0.1:25569 40100 A")).is_err(), "id missing");
    }
}
