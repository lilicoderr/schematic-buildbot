//! The task board: tasks with priority, requirements and dependencies; a bot claims one under a
//! lease that must be renewed, otherwise the task goes back to the pool.

use super::{dist2, BotId, Caps, Pos, Role, TaskId, Tick};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    Build,
    Gather,
    Farm,
    Haul,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskState {
    Open,
    Claimed { by: BotId, until: Tick },
    Done,
    /// Out of attempts.
    Failed,
}

#[derive(Debug, Clone)]
pub struct Task {
    pub id: TaskId,
    pub kind: TaskKind,
    pub role: Role,
    pub priority: u8,
    pub min_health: f32,
    pub pos: Pos,
    pub deps: Vec<TaskId>,
    pub label: String,
    pub state: TaskState,
    pub attempts: u32,
    pub max_attempts: u32,
    /// The bot that failed it last (it is not offered the task again before someone else).
    pub failed_by: Option<BotId>,
}

#[derive(Debug, Default)]
pub struct TaskBoard {
    tasks: BTreeMap<TaskId, Task>,
    next: TaskId,
}

impl TaskBoard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn post(&mut self, kind: TaskKind, role: Role, priority: u8, pos: Pos, label: &str) -> TaskId {
        self.next += 1;
        let id = self.next;
        let task = Task {
            id,
            kind,
            role,
            priority,
            min_health: 0.0,
            pos,
            deps: Vec::new(),
            label: label.to_string(),
            state: TaskState::Open,
            attempts: 0,
            max_attempts: 3,
            failed_by: None,
        };
        self.tasks.insert(id, task);
        id
    }

    pub fn get(&self, id: TaskId) -> Option<&Task> {
        self.tasks.get(&id)
    }

    pub fn get_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.get_mut(&id)
    }

    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.tasks.values()
    }

    pub fn held_by(&self, bot: BotId) -> Option<TaskId> {
        self.tasks.values().find(|t| matches!(t.state, TaskState::Claimed { by, .. } if by == bot)).map(|t| t.id)
    }

    fn is_done(&self, id: TaskId) -> bool {
        self.tasks.get(&id).is_some_and(|t| t.state == TaskState::Done)
    }

    /// Open, dependencies done, and nobody is holding it.
    pub fn ready(&self, t: &Task) -> bool {
        t.state == TaskState::Open && t.deps.iter().all(|d| self.is_done(*d))
    }

    /// Give `bot` (acting as `role`) the best ready task, or the one it already holds.
    /// Best: highest priority, then nearest, then lowest id.
    pub fn claim(&mut self, bot: BotId, role: Role, caps: &Caps, now: Tick, lease: Tick) -> Option<TaskId> {
        if let Some(id) = self.held_by(bot) {
            return Some(id);
        }
        let best = self
            .tasks
            .values()
            .filter(|t| t.role == role && self.ready(t) && caps.health >= t.min_health && t.failed_by != Some(bot))
            .min_by_key(|t| (std::cmp::Reverse(t.priority), dist2(caps.pos, t.pos), t.id))
            .map(|t| t.id)?;
        let t = self.tasks.get_mut(&best)?;
        t.state = TaskState::Claimed { by: bot, until: now + lease };
        Some(best)
    }

    /// Extend the lease; false when `bot` no longer holds the task.
    pub fn renew(&mut self, bot: BotId, id: TaskId, now: Tick, lease: Tick) -> bool {
        match self.tasks.get_mut(&id) {
            Some(t) if matches!(t.state, TaskState::Claimed { by, .. } if by == bot) => {
                t.state = TaskState::Claimed { by: bot, until: now + lease };
                true
            }
            _ => false,
        }
    }

    pub fn complete(&mut self, bot: BotId, id: TaskId) -> bool {
        match self.tasks.get_mut(&id) {
            Some(t) if matches!(t.state, TaskState::Claimed { by, .. } if by == bot) => {
                t.state = TaskState::Done;
                true
            }
            _ => false,
        }
    }

    /// The holder gives up: back to the pool, or `Failed` after `max_attempts`.
    pub fn fail(&mut self, bot: BotId, id: TaskId) -> bool {
        match self.tasks.get_mut(&id) {
            Some(t) if matches!(t.state, TaskState::Claimed { by, .. } if by == bot) => {
                Self::retry(t, Some(bot));
                true
            }
            _ => false,
        }
    }

    fn retry(t: &mut Task, by: Option<BotId>) {
        t.attempts += 1;
        t.failed_by = by;
        t.state = if t.attempts >= t.max_attempts { TaskState::Failed } else { TaskState::Open };
    }

    /// Leases that ran out go back to the pool (counted as an attempt). Returns the tasks.
    pub fn expire(&mut self, now: Tick) -> Vec<TaskId> {
        let mut out = Vec::new();
        for t in self.tasks.values_mut() {
            if let TaskState::Claimed { by, until } = t.state {
                if until <= now {
                    Self::retry(t, Some(by));
                    out.push(t.id);
                }
            }
        }
        out
    }

    /// A bot left the team: release what it held without counting an attempt.
    pub fn release_all(&mut self, bot: BotId) -> Vec<TaskId> {
        let mut out = Vec::new();
        for t in self.tasks.values_mut() {
            if matches!(t.state, TaskState::Claimed { by, .. } if by == bot) {
                t.state = TaskState::Open;
                out.push(t.id);
            }
        }
        out
    }

    pub fn count_open(&self, role: Role) -> usize {
        self.tasks.values().filter(|t| t.role == role && t.state == TaskState::Open).count()
    }

    pub fn all_finished(&self) -> bool {
        self.tasks.values().all(|t| matches!(t.state, TaskState::Done | TaskState::Failed))
    }
}
