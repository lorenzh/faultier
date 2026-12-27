//! Deterministic scheduler. All times are elapsed seconds supplied by the host.
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug)]
pub struct Plan {
    pub name: String,
    pub timezone: String,
    pub concurrency: usize,
    pub steps: Vec<Step>,
}

#[derive(Debug)]
pub struct Step {
    pub id: String,
    pub needs: Vec<usize>,
    pub action: Action,
}

#[derive(Debug)]
pub enum Action {
    Timer {
        label: String,
        duration: u64,
        budget: Option<u64>,
        retry: Option<Retry>,
    },
    Gate {
        approvers: Vec<String>,
        timeout: Option<u64>,
    },
}

#[derive(Debug)]
pub struct Retry {
    pub on: Vec<String>,
    pub backoff: u64,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Input {
    Vote {
        step: String,
        by: String,
        approve: bool,
    },
    Interrupt {
        step: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Phase {
    Pending,
    Running {
        end: u64,
        budget_at: Option<u64>,
    },
    Retrying {
        at: u64,
    },
    Waiting {
        approved: Vec<String>,
        deadline: Option<u64>,
    },
    Done,
    Vetoed,
    Skipped,
}

#[derive(Debug, Serialize)]
pub struct Task {
    pub id: String,
    pub attempts: u32,
    pub since: u64,
    #[serde(flatten)]
    pub phase: Phase,
}

#[derive(Debug, Serialize)]
pub struct Event {
    pub at: u64,
    pub step: String,
    pub message: String,
}

#[derive(Debug)]
pub struct Run<'a> {
    pub plan: &'a Plan,
    pub now: u64,
    pub tasks: Vec<Task>,
    pub events: Vec<Event>,
}

impl Phase {
    fn next_change(&self) -> Option<u64> {
        match *self {
            Self::Running { end, budget_at } => Some(budget_at.unwrap_or(end).min(end)),
            Self::Retrying { at } => Some(at),
            Self::Waiting { deadline, .. } => deadline,
            _ => None,
        }
    }
}

impl<'a> Run<'a> {
    pub fn new(plan: &'a Plan) -> Self {
        let tasks = plan
            .steps
            .iter()
            .map(|step| Task {
                id: step.id.clone(),
                attempts: 0,
                since: 0,
                phase: Phase::Pending,
            })
            .collect();
        let mut run = Self {
            plan,
            tasks,
            now: 0,
            events: Vec::new(),
        };
        run.settle();
        run
    }

    pub fn next_change(&self) -> Option<u64> {
        self.tasks
            .iter()
            .filter_map(|t| t.phase.next_change())
            .min()
    }

    pub fn status(&self) -> &'static str {
        if self
            .tasks
            .iter()
            .any(|t| matches!(t.phase, Phase::Running { .. } | Phase::Retrying { .. }))
        {
            "running"
        } else if self
            .tasks
            .iter()
            .any(|t| matches!(t.phase, Phase::Waiting { .. }))
        {
            "waiting"
        } else if self.tasks.iter().any(|t| t.phase == Phase::Vetoed) {
            "staying_on_sofa"
        } else {
            "complete"
        }
    }

    /// Visit every boundary, even when the host was asleep for several days.
    pub fn advance(&mut self, to: u64) -> Result<()> {
        ensure!(to >= self.now, "cannot move the clock backwards");
        while let Some(at) = self.next_change().filter(|at| *at <= to) {
            self.now = at;
            self.settle();
        }
        self.now = to;
        Ok(())
    }

    fn set(&mut self, i: usize, phase: Phase, message: impl Into<String>) {
        let t = &mut self.tasks[i];
        t.since = self.now;
        t.phase = phase;
        self.events.push(Event {
            at: self.now,
            step: t.id.clone(),
            message: message.into(),
        });
    }

    fn settle(&mut self) {
        use Phase::*;
        for i in 0..self.tasks.len() {
            match self.tasks[i].phase {
                Running { end, .. } if end <= self.now => self.set(i, Done, "Completed"),
                Running {
                    end,
                    budget_at: Some(at),
                } if at <= self.now => {
                    self.tasks[i].phase = Running {
                        end,
                        budget_at: None,
                    };
                    self.events.push(Event {
                        at: self.now,
                        step: self.tasks[i].id.clone(),
                        message: "Budget reached. Rolled over.".into(),
                    });
                }
                Retrying { at } if at <= self.now => self.tasks[i].phase = Pending,
                Waiting {
                    deadline: Some(at), ..
                } if at <= self.now => {
                    self.set(i, Vetoed, "Approval timed out. Stayed on the sofa.")
                }
                _ => {}
            }
        }
        let mut active = self
            .tasks
            .iter()
            .filter(|t| matches!(t.phase, Running { .. }))
            .count();
        // A veto can propagate against declaration order. Gates never occupy a timer slot.
        loop {
            let mut skipped = false;
            for (i, step) in self.plan.steps.iter().enumerate() {
                if self.tasks[i].phase != Pending {
                    continue;
                }
                if step
                    .needs
                    .iter()
                    .any(|&n| matches!(self.tasks[n].phase, Vetoed | Skipped))
                {
                    self.set(i, Skipped, "Dependency declined");
                    skipped = true;
                    continue;
                }
                if !step.needs.iter().all(|&n| self.tasks[n].phase == Done) {
                    continue;
                }
                match &step.action {
                    Action::Timer {
                        duration,
                        budget,
                        label,
                        ..
                    } if active < self.plan.concurrency => {
                        active += 1;
                        self.tasks[i].attempts += 1;
                        self.set(
                            i,
                            Running {
                                end: self.now.saturating_add(*duration),
                                budget_at: budget.map(|b| self.now.saturating_add(b)),
                            },
                            format!("Started {label}"),
                        );
                    }
                    Action::Gate { approvers, timeout } => {
                        self.set(
                            i,
                            Waiting {
                                approved: vec![],
                                deadline: timeout.map(|t| self.now.saturating_add(t)),
                            },
                            format!("Waiting for {}", approvers.join(", ")),
                        );
                    }
                    _ => {}
                }
            }
            if !skipped {
                break;
            }
        }
    }

    pub fn apply(&mut self, input: &Input) -> Result<()> {
        use Phase::*;
        let id = match input {
            Input::Vote { step, .. } | Input::Interrupt { step, .. } => step,
        };
        let Some(i) = self.tasks.iter().position(|t| t.id == *id) else {
            bail!("unknown step '{id}'")
        };
        let task = &self.tasks[i];
        match (input, &self.plan.steps[i].action, &task.phase) {
            (
                Input::Vote { by, approve, .. },
                Action::Gate { approvers, .. },
                Waiting { approved, deadline },
            ) => {
                ensure!(approvers.contains(by), "{by} is not an approver for {id}");
                ensure!(!approved.contains(by), "{by} has already voted");
                if !approve {
                    self.set(i, Vetoed, format!("{by} vetoed. Stayed on the sofa."));
                } else {
                    let mut votes = approved.clone();
                    votes.push(by.clone());
                    let next = if votes.len() == approvers.len() {
                        Done
                    } else {
                        Waiting {
                            approved: votes,
                            deadline: *deadline,
                        }
                    };
                    self.set(i, next, format!("{by} approved"));
                }
            }
            (
                Input::Interrupt { reason, .. },
                Action::Timer {
                    retry: Some(rule), ..
                },
                Running { .. },
            ) => {
                ensure!(rule.on.contains(reason), "{id} cannot retry on '{reason}'");
                ensure!(
                    rule.limit.is_none_or(|limit| task.attempts < limit),
                    "attempt limit reached for {id}"
                );
                self.set(
                    i,
                    Retrying {
                        at: self.now.saturating_add(rule.backoff),
                    },
                    format!("{reason}. Retrying in {}s.", rule.backoff),
                );
            }
            (Input::Vote { .. }, ..) => bail!("{id} is not waiting for approval"),
            _ => bail!("{id} is not running or has no retry policy"),
        }
        self.settle();
        Ok(())
    }
}
