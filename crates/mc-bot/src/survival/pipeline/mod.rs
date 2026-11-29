//! Gathering and building as one job: gather until the build's whole material list, scaffold
//! included, is carried or stored; bring it to the building site; hand over to
//! [`crate::survival::build`]. See docs/SURVIVAL.md.

pub mod deliver;
pub mod saved;

#[cfg(test)]
mod tests;

use crate::exec_repair::Offset;
use crate::nav::Cell;
use crate::plan::Plan;
use crate::survival::build::needs::{check, needs, Needs, Shortfall, Stock};
use crate::survival::build::prepare::filled_cells;
use crate::survival::run::protect::Area;
use crate::survival::run::wood::Woods;
use crate::survival::run::{out_of_reach, Body, Fail, Outcome, Run};
use crate::world::BlockPos;

/// Gather and deliver again at most this often: hauling and crafting the staging chest can use
/// up a little of what was gathered.
const ROUNDS: usize = 3;

/// What the build needs and where it goes.
#[derive(Debug, Clone)]
pub struct Job {
    pub needs: Needs,
    pub scaffold: String,
    /// The cell the bot stands on when the build starts.
    pub site: Cell,
    /// The columns the build fills: gathering never digs or places there.
    pub footprint: Area,
}

impl Job {
    /// `Err`: the states of the plan survival cannot build, so nothing should be gathered.
    pub fn new(plan: &Plan, site: Cell, scaffold: &str, known_item: &dyn Fn(&str) -> bool) -> Result<Job, Vec<String>> {
        let needs = needs(plan, known_item);
        if !needs.unsupported.is_empty() {
            return Err(needs.unsupported);
        }
        let cells = filled_cells(plan, Offset::between(plan.header.start, site));
        let (xs, zs) = (cells.iter().map(|c| c.x), cells.iter().map(|c| c.z));
        let min = (xs.clone().min().unwrap_or(site.0), zs.clone().min().unwrap_or(site.2));
        let max = (xs.max().unwrap_or(site.0), zs.max().unwrap_or(site.2));
        Ok(Job { needs, scaffold: scaffold.to_string(), site, footprint: Area::new(min, max) })
    }

    /// Everything to have at the site: the blocks, the scaffold, and the pickaxe that gets
    /// cobblestone scaffold back.
    pub fn shopping(&self) -> Stock {
        let mut list = self.needs.blocks.clone();
        let spare = self.needs.scaffold_required();
        if spare > 0 {
            *list.entry(self.scaffold.clone()).or_default() += spare;
            if self.scaffold == "cobblestone" {
                list.entry("stone_pickaxe".into()).or_insert(1);
            }
        }
        list
    }
}

#[derive(Debug, PartialEq)]
pub enum Provision {
    /// The bot stands on the site; the build can restock from these chests.
    Ready { chests: Vec<BlockPos> },
    /// Materials the bot cannot get. Nothing was gathered for them.
    Refused(Vec<String>),
    /// Gathering or hauling did not finish (it resumes from the saved state).
    Stopped(Outcome),
    /// Still short after every round.
    Short(Vec<Shortfall>),
}

impl<B: Body> Run<B> {
    /// Get the job's materials to its site.
    pub fn provision(&mut self, job: &Job) -> Provision {
        if !self.protected.contains(&job.footprint) {
            self.protected.push(job.footprint);
        }
        let wanted = job.shopping();
        self.woods = Woods::for_wanted(&wanted);
        let never = out_of_reach(&self.current_plan(&wanted));
        if !never.is_empty() {
            return Provision::Refused(never);
        }
        let mut short = Vec::new();
        for _ in 0..ROUNDS {
            match self.run(&wanted) {
                Outcome::Done => {}
                other => return Provision::Stopped(other),
            }
            let hauled = match self.deliver(job) {
                Err(Fail::Died) => self.recover(),
                other => other,
            };
            match hauled {
                Ok(()) => {}
                Err(Fail::Soft(why)) => return Provision::Stopped(Outcome::Stuck(format!("hauling: {why}"))),
                Err(e) => {
                    self.state.save();
                    return Provision::Stopped(Outcome::Interrupted(e.to_string()));
                }
            }
            match check(&job.needs, &self.on_site(job), Some(&job.scaffold)) {
                Ok(_) if self.body.feet() == job.site => return Provision::Ready { chests: self.site_chests(job) },
                Ok(_) => short = Vec::new(),
                Err(list) => short = list,
            }
        }
        match short.is_empty() {
            true => Provision::Stopped(Outcome::Stuck("hauling: the bot does not stay at the site".into())),
            false => Provision::Short(short),
        }
    }
}
