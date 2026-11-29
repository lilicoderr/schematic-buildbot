//! The pipeline's own resume file: where the build goes and what the scaffold is. Which phase
//! comes next is not stored: a build resume file means building, anything else means gathering,
//! which is done at once when nothing is missing.

use crate::nav::Cell;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub site: Cell,
    pub scaffold: String,
}

const HEADER: &str = "bbpipeline 1";

pub fn render(plan_id: u64, s: &Saved) -> String {
    format!("{HEADER}\n{plan_id:016x} {} {} {} {}\n", s.scaffold, s.site.0, s.site.1, s.site.2)
}

/// The saved job from the file's text (`None`: no file). A file that does not belong to this
/// plan is an error, so it is neither ignored nor overwritten.
pub fn resume(text: Option<&str>, plan_id: u64) -> Result<Option<Saved>, &'static str> {
    let Some(text) = text else { return Ok(None) };
    parse(text, plan_id).map(Some).ok_or("it is damaged or belongs to another blueprint or version")
}

fn parse(text: &str, plan_id: u64) -> Option<Saved> {
    let mut lines = text.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let mut f = lines.next()?.split(' ');
    if u64::from_str_radix(f.next()?, 16).ok()? != plan_id {
        return None;
    }
    let scaffold = f.next()?.to_string();
    let mut n = || f.next()?.parse::<i32>().ok();
    Some(Saved { site: (n()?, n()?, n()?), scaffold })
}

pub fn save(path: &Path, plan_id: u64, s: &Saved) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, render(plan_id, s))?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_plan_resumes() {
        let s = Saved { site: (-3, 64, 8), scaffold: "dirt".into() };
        assert_eq!(resume(Some(&render(7, &s)), 7), Ok(Some(s.clone())));
        assert_eq!(resume(None, 7), Ok(None));
        assert!(resume(Some(&render(7, &s)), 8).is_err() && resume(Some("x"), 7).is_err());
    }
}
