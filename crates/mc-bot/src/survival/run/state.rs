//! What survives a restart. The tasks themselves are not stored: the plan is made again from
//! what the bot carries and has stored, so only places and chest contents need remembering.

use crate::nav::Cell;
use crate::survival::nether::dimension::Dim;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct State {
    /// Placed stations by block name.
    pub stations: BTreeMap<String, Cell>,
    /// Chests the bot placed, with what it put in.
    pub chests: Vec<(Cell, BTreeMap<String, u32>)>,
    pub death: Option<Cell>,
    /// When the bot died, in seconds since the Unix epoch (the drops despawn after five minutes).
    pub death_at: Option<u64>,
    /// The dimension the bot died in (`None` for files from before it was recorded).
    pub death_dim: Option<Dim>,
    /// Where the portal stands in each dimension (by dimension name) the bot used one in.
    pub portal_in: BTreeMap<String, Cell>,
    /// The stronghold's End portal block the bot entered through.
    pub end_portal: Option<Cell>,
    /// Blocks the bot placed and has not taken back.
    pub placed: BTreeSet<Cell>,
    pub home: Option<Cell>,
    /// The early order's stack of cooked meat was reached once: it is not farmed again.
    pub meat_done: bool,
    /// The server and goal this file belongs to ([`identity`]).
    pub world: Option<String>,
    /// Seconds of run time used by earlier sessions (the `--minutes` budget carries over).
    pub elapsed: u64,
    /// When this session began; `None` counts no time (tests, in-memory states).
    pub since: Option<std::time::Instant>,
    /// Where to save; `None` keeps it in memory.
    pub path: Option<PathBuf>,
}

const HEADER: &str = "survival-state 1";

fn cell(words: &[&str]) -> Option<Cell> {
    Some((words.first()?.parse().ok()?, words.get(1)?.parse().ok()?, words.get(2)?.parse().ok()?))
}

fn show(c: Cell) -> String {
    format!("{} {} {}", c.0, c.1, c.2)
}

impl State {
    pub fn to_text(&self) -> String {
        let mut out = format!("{HEADER}\n");
        out.extend(self.world.as_ref().map(|w| format!("world {w}\n")));
        out.push_str(&format!("elapsed {}
", self.used()));
        out.extend(self.home.map(|c| format!("home {}\n", show(c))));
        if self.meat_done {
            out.push_str("meat-done\n");
        }
        out.extend(self.death.map(|c| {
            let dim = self.death_dim.map_or(String::new(), |d| format!(" {}", d.name()));
            format!("death {} {}{dim}\n", show(c), self.death_at.unwrap_or(0))
        }));
        out.extend(self.portal_in.iter().map(|(d, &c)| format!("portal {d} {}\n", show(c))));
        out.extend(self.end_portal.map(|c| format!("end_portal {}\n", show(c))));
        out.extend(self.stations.iter().map(|(n, &c)| format!("station {n} {}\n", show(c))));
        out.extend(self.placed.iter().map(|&c| format!("placed {}\n", show(c))));
        for (at, items) in &self.chests {
            let items: String = items.iter().map(|(i, n)| format!(" {i}:{n}")).collect();
            out.push_str(&format!("chest {}{items}\n", show(*at)));
        }
        out
    }

    pub fn parse(text: &str) -> Option<State> {
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let mut s = State::default();
        for line in lines {
            let w: Vec<&str> = line.split_whitespace().collect();
            // blank lines and keys from a newer version are skipped, not a reason to reject the file
            let Some(&key) = w.first() else { continue };
            match key {
                "world" => s.world = Some(w.get(1)?.to_string()),
                "elapsed" => s.elapsed = w.get(1)?.parse().ok()?,
                "home" => s.home = Some(cell(&w[1..])?),
                "meat-done" => s.meat_done = true,
                "death" => {
                    s.death = Some(cell(&w[1..])?);
                    s.death_at = w.get(4).and_then(|t| t.parse().ok()).filter(|&t| t > 0);
                    s.death_dim = w.get(5).and_then(|d| Dim::parse(d));
                }
                "portal" => {
                    s.portal_in.insert(w.get(1)?.to_string(), cell(w.get(2..)?)?);
                }
                "end_portal" => s.end_portal = Some(cell(&w[1..])?),
                "placed" => {
                    s.placed.insert(cell(&w[1..])?);
                }
                "station" => {
                    s.stations.insert(w.get(1)?.to_string(), cell(w.get(2..)?)?);
                }
                "chest" => {
                    let items = w.get(4..)?.iter().map(|p| {
                        let (i, n) = p.split_once(':')?;
                        Some((i.to_string(), n.parse().ok()?))
                    });
                    s.chests.push((cell(&w[1..])?, items.collect::<Option<_>>()?));
                }
                _ => {}
            }
        }
        Some(s)
    }

    /// Seconds of run time used so far, this session and the earlier ones.
    pub fn used(&self) -> u64 {
        self.elapsed + self.since.map_or(0, |t| t.elapsed().as_secs())
    }

    /// A missing file is a fresh start; an unreadable one is an error, never overwritten.
    pub fn load(path: PathBuf) -> std::io::Result<State> {
        let mut s = match std::fs::read_to_string(&path) {
            Ok(text) => State::parse(&text)
                .ok_or_else(|| std::io::Error::other(format!("{} is not a survival state file", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(e) => return Err(e),
        };
        s.path = Some(path);
        Ok(s)
    }

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        let part = path.with_extension("part");
        if std::fs::write(&part, self.to_text()).and_then(|()| std::fs::rename(&part, path)).is_err() {
            eprintln!("warning: could not save {}", path.display());
        }
    }

    /// Tie the state to `id`. `false`: it belongs to another server or goal, and its
    /// places must not be trusted. A file from before this record is adopted.
    pub fn bind(&mut self, id: &str) -> bool {
        self.world.get_or_insert_with(|| id.to_string()) == id
    }

    pub fn stored(&self, item: &str) -> u32 {
        self.chests.iter().filter_map(|c| c.1.get(item)).sum()
    }
}

/// Names a server and what is wanted there (FNV-1a, stable across builds).
pub fn identity(server: &str, wanted: &BTreeMap<String, u32>) -> String {
    let goal: String = wanted.iter().map(|(i, n)| format!(" {i}:{n}")).collect();
    let bytes = format!("{server}{goal}").into_bytes();
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_only_resumed_where_it_was_made() {
        let wanted = BTreeMap::from([("dirt".to_string(), 3)]);
        let here = identity("a:25565", &wanted);
        assert_ne!(here, identity("b:25565", &wanted));
        assert_ne!(here, identity("a:25565", &BTreeMap::new()));
        let mut s = State::default();
        assert!(s.bind(&here) && s.bind(&here));
        let mut back = State::parse(&s.to_text()).unwrap();
        assert!(back.bind(&here) && !back.bind("other"));
    }

    #[test]
    fn the_time_budget_carries_over_a_restart() {
        let mut s = State { elapsed: 540, ..Default::default() };
        assert_eq!(s.used(), 540);
        s.since = Some(std::time::Instant::now() - std::time::Duration::from_secs(60));
        assert!(s.used() >= 600);
        let back = State::parse(&s.to_text()).unwrap();
        assert!(back.elapsed >= 600 && back.since.is_none(), "saved as the sum, this session's clock restarts");
    }

    #[test]
    fn text_round_trip() {
        let mut s = State { home: Some((1, 64, -2)), death: Some((0, 12, 5)), death_at: Some(1700), ..Default::default() };
        s.stations.insert("furnace".into(), (3, 64, 3));
        s.chests.push(((4, 64, 4), BTreeMap::from([("dirt".to_string(), 70)])));
        assert_eq!(State::parse(&s.to_text()), Some(s));
        assert_eq!(State::parse("something else"), None);
    }

    #[test]
    fn the_death_dimension_and_the_portals_survive_a_restart() {
        let mut s = State { death: Some((5, 40, 5)), death_at: Some(1700), death_dim: Some(Dim::Nether), ..Default::default() };
        s.portal_in.insert("overworld".into(), (100, 64, -20));
        s.portal_in.insert("nether".into(), (12, 70, -3));
        s.end_portal = Some((-4, 60, 9));
        let text = s.to_text();
        assert!(text.contains("death 5 40 5 1700 nether") && text.contains("portal nether 12 70 -3") && text.contains("end_portal -4 60 9"));
        assert_eq!(State::parse(&text), Some(s));
    }

    #[test]
    fn a_file_from_before_the_portals_and_the_death_dimension_still_loads() {
        let old = "survival-state 1\nworld abc\nelapsed 30\nhome 1 64 -2\ndeath 0 12 5 1700\nstation furnace 3 64 3\n";
        let s = State::parse(old).expect("an old state file is still read");
        assert_eq!(s.death, Some((0, 12, 5)));
        assert_eq!(s.death_dim, None, "unknown: the death is taken as the body's own dimension");
        assert!(s.portal_in.is_empty() && s.end_portal.is_none());
        assert_eq!(s.stations.get("furnace"), Some(&(3, 64, 3)));
    }

    #[test]
    fn unknown_keys_and_blank_lines_are_skipped_not_fatal() {
        let text = "survival-state 1\nfuture_key 1 2 3\n\nhome 1 64 -2\n";
        let s = State::parse(text).expect("a newer file still loads");
        assert_eq!(s.home, Some((1, 64, -2)));
    }
}
