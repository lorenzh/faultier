//! Translate a strict YAML document into an indexed dependency graph.
use anyhow::{Context, Result, bail, ensure};
use faultier_core::{Action, Plan, Retry, Step};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Workflow {
    name: String,
    timezone: Option<String>,
    max_concurrency: Option<usize>,
    steps: Vec<RawStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RawStep {
    id: String,
    #[serde(default)]
    needs: Vec<String>,
    run: Option<String>,
    with: Option<BTreeMap<String, String>>,
    duration: Option<String>,
    budget: Option<String>,
    on_budget_exceeded: Option<String>,
    retry: Option<RetrySpec>,
    gate: Option<Gate>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetrySpec {
    on: Vec<String>,
    backoff: String,
    attempts: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Gate {
    approvers: Vec<String>,
    require: Option<String>,
    timeout: Option<String>,
    on_timeout: Option<String>,
}

pub fn seconds(spec: &str) -> Result<u64> {
    let factor = match spec.as_bytes().last() {
        Some(b's') => 1,
        Some(b'm') => 60,
        Some(b'h') => 3600,
        Some(b'd') => 86400,
        _ => bail!("expected a duration such as 30s, 20m, 2h or 1d"),
    };
    let n = &spec[..spec.len() - 1];
    ensure!(
        n.bytes().all(|c| c.is_ascii_digit()),
        "invalid duration '{spec}'"
    );
    n.parse::<u64>()
        .ok()
        .and_then(|v| v.checked_mul(factor))
        .filter(|v| (1..=365 * 86400).contains(v))
        .with_context(|| format!("duration '{spec}' must be between 1s and 365d"))
}

fn unique(ids: &[String]) -> Result<()> {
    let mut seen = HashSet::new();
    for id in ids {
        ensure!(
            !id.is_empty()
                && id.len() <= 64
                && !id.starts_with('-')
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)),
            "invalid identifier '{id}'"
        );
        ensure!(seen.insert(id), "duplicate identifier '{id}'");
    }
    Ok(())
}

impl RawStep {
    fn action(self) -> Result<Action> {
        if let Some(gate) = self.gate {
            ensure!(
                self.run.is_none()
                    && self.duration.is_none()
                    && self.with.is_none()
                    && self.budget.is_none()
                    && self.on_budget_exceeded.is_none()
                    && self.retry.is_none(),
                "gate cannot have activity fields"
            );
            ensure!(
                !gate.approvers.is_empty(),
                "gate needs at least one approver"
            );
            unique(&gate.approvers)?;
            ensure!(
                gate.require.as_deref().unwrap_or("all") == "all",
                "only require: all is supported"
            );
            ensure!(
                gate.on_timeout.as_deref().unwrap_or("stay_on_sofa") == "stay_on_sofa",
                "unknown timeout policy"
            );
            return Ok(Action::Gate {
                approvers: gate.approvers,
                timeout: gate.timeout.as_deref().map(seconds).transpose()?,
            });
        }
        let mut label = self.run.context("expected run or gate")?;
        let (default, keys): (_, &[&str]) = match label.as_str() {
            "sofa.claim" => (60, &["spot"]),
            "tv.play" => (108 * 60, &["topic", "volume"]),
            "human.sleep" => (107 * 60, &[]),
            "rest.wait" => (0, &[]),
            _ => bail!("unknown activity '{label}'"),
        };
        let duration = self
            .duration
            .as_deref()
            .map(seconds)
            .transpose()?
            .unwrap_or(default);
        ensure!(duration > 0, "rest.wait needs a duration");
        for (k, v) in self.with.unwrap_or_default() {
            ensure!(
                keys.contains(&k.as_str()),
                "unsupported option '{k}' for {label}"
            );
            ensure!(
                !v.trim().is_empty() && v.len() <= 120 && !v.chars().any(char::is_control),
                "invalid value for '{k}'"
            );
            label.push_str(&format!(" {k}={v}"));
        }
        let budget = self.budget.as_deref().map(seconds).transpose()?;
        if let Some(policy) = self.on_budget_exceeded {
            ensure!(
                budget.is_some() && policy == "roll_over",
                "onBudgetExceeded requires a budget and roll_over"
            );
        }
        let retry = if let Some(spec) = self.retry {
            unique(&spec.on)?;
            ensure!(
                !spec.on.is_empty() && spec.attempts != Some(0),
                "retry requires triggers and a positive attempt limit"
            );
            Some(Retry {
                on: spec.on,
                backoff: seconds(&spec.backoff)?,
                limit: spec.attempts,
            })
        } else {
            None
        };
        Ok(Action::Timer {
            label,
            duration,
            budget,
            retry,
        })
    }
}

pub fn parse(source: &str) -> Result<Plan> {
    ensure!(source.len() <= 256 * 1024, "workflow exceeds 256 KiB");
    let w: Workflow = serde_yaml_ng::from_str(source).context("invalid workflow YAML")?;
    let timezone = w.timezone.unwrap_or_else(|| "UTC".into());
    timezone
        .parse::<chrono_tz::Tz>()
        .context("unknown timezone")?;
    let concurrency = w.max_concurrency.unwrap_or(1);
    ensure!(
        (1..=256).contains(&concurrency),
        "maxConcurrency must be 1 to 256"
    );
    ensure!(
        (1..=256).contains(&w.steps.len()),
        "expected 1 to 256 steps"
    );
    ensure!(
        !w.name.trim().is_empty() && !w.name.chars().any(char::is_control) && w.name.len() <= 100,
        "invalid workflow name"
    );
    let ids: Vec<_> = w.steps.iter().map(|s| s.id.clone()).collect();
    unique(&ids)?;
    let index: HashMap<_, _> = ids.into_iter().enumerate().map(|(i, id)| (id, i)).collect();
    let mut steps = Vec::new();
    for s in w.steps {
        let id = s.id.clone();
        unique(&s.needs)?;
        let needs = s
            .needs
            .iter()
            .map(|n| {
                index
                    .get(n)
                    .copied()
                    .with_context(|| format!("{id}: unknown dependency '{n}'"))
            })
            .collect::<Result<Vec<_>>>()?;
        let action = s.action().with_context(|| format!("step '{id}'"))?;
        steps.push(Step { id, needs, action });
    }
    let mut done = vec![false; steps.len()];
    while done.contains(&false) {
        let mut changed = false;
        for (i, s) in steps.iter().enumerate() {
            if !done[i] && s.needs.iter().all(|&n| done[n]) {
                done[i] = true;
                changed = true;
            }
        }
        ensure!(changed, "dependency cycle");
    }
    Ok(Plan {
        name: w.name,
        timezone,
        concurrency,
        steps,
    })
}
