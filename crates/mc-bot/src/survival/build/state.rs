//! The resume file: which plan, how far it got, and where it was built.

use crate::exec_repair::Offset;
use crate::plan::Plan;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Saved {
    pub steps_done: usize,
    pub off: Offset,
}

/// FNV-1a of the plan text: a different blueprint or origin never resumes this file.
pub fn fingerprint(plan: &Plan) -> u64 {
    plan.to_text().bytes().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

pub fn render(plan_id: u64, s: Saved) -> String {
    format!("bbsurvival 1\n{plan_id:016x} {} {} {} {}\n", s.steps_done, s.off.dx, s.off.dy, s.off.dz)
}

/// `None` for another plan or an unreadable file.
pub fn parse(text: &str, plan_id: u64) -> Option<Saved> {
    let mut lines = text.lines();
    if lines.next()? != "bbsurvival 1" {
        return None;
    }
    let mut f = lines.next()?.split(' ');
    if u64::from_str_radix(f.next()?, 16).ok()? != plan_id {
        return None;
    }
    let steps_done = f.next()?.parse().ok()?;
    let mut n = || f.next()?.parse::<i32>().ok();
    Some(Saved { steps_done, off: Offset { dx: n()?, dy: n()?, dz: n()? } })
}

/// The resume position from the file's text (`None`: no file). A file that does not belong to
/// this plan is an error, so it is neither ignored nor overwritten.
pub fn resume(text: Option<&str>, plan_id: u64) -> Result<Option<Saved>, &'static str> {
    match text {
        None => Ok(None),
        Some(t) => parse(t, plan_id).map(Some).ok_or("it is damaged or belongs to another blueprint or version"),
    }
}

/// Written through a temporary file, so a crash never leaves half a line.
pub fn save(path: &Path, plan_id: u64, s: Saved) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, render(plan_id, s))?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_plan_resumes() {
        let s = Saved { steps_done: 17, off: Offset { dx: -3, dy: 0, dz: 8 } };
        assert_eq!(parse(&render(42, s), 42), Some(s));
        assert_eq!(parse(&render(42, s), 43), None);
        assert_eq!(parse("bbsurvival 1\n", 42), None);
        assert_eq!(resume(None, 42), Ok(None));
        assert_eq!(resume(Some(&render(42, s)), 42), Ok(Some(s)));
        assert!(resume(Some(&render(42, s)), 43).is_err() && resume(Some(""), 42).is_err());
    }
}
