use anyhow::{Context, Result};
use chrono::DateTime;
use chrono_tz::Tz;
use faultier_core::{Action, Phase, Run};
use serde_json::json;

fn duration(s: u64) -> String {
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn show(run: &Run<'_>, started: i64, manual: bool, json: bool, log: bool) -> Result<()> {
    let tz: Tz = run.plan.timezone.parse()?;
    if json {
        let value = if log {
            json!(run.events)
        } else {
            json!({"name":run.plan.name,"timezone":run.plan.timezone,"started":started,"elapsed":run.now,
                "manual":manual,"status":run.status(),"steps":run.tasks,"next_change":run.next_change()})
        };
        println!("{value}");
        return Ok(());
    }
    println!(
        "FAULTIER  /  {}  /  {}  /  {}  +{}",
        run.plan.name,
        run.status(),
        if manual { "manual" } else { "live" },
        duration(run.now)
    );
    if !log {
        let finished = run
            .tasks
            .iter()
            .filter(|t| matches!(t.phase, Phase::Done | Phase::Skipped | Phase::Vetoed))
            .count();
        let running = run
            .tasks
            .iter()
            .filter(|t| matches!(t.phase, Phase::Running { .. }))
            .count();
        let total = run.tasks.len();
        let filled = 20 * finished / total;
        println!(
            "[{}{}]  {finished}/{total} settled  ·  {running}/{} timers",
            "=".repeat(filled),
            " ".repeat(20 - filled),
            run.plan.concurrency
        );
        let width = run
            .tasks
            .iter()
            .map(|t| t.id.len())
            .max()
            .unwrap_or(0)
            .max(12);
        println!("\n{:<width$}  {:<10}  DETAIL", "ACTIVITY", "STATE");
        for (t, s) in run.tasks.iter().zip(&run.plan.steps) {
            let (phase, detail) = match &t.phase {
                Phase::Pending => ("pending", String::new()),
                Phase::Running { end, .. } => (
                    "running",
                    format!("{} left · attempt {}", duration(end - run.now), t.attempts),
                ),
                Phase::Retrying { at } => ("retrying", format!("in {}", duration(at - run.now))),
                Phase::Waiting { approved, deadline } => {
                    let Action::Gate { approvers, .. } = &s.action else {
                        unreachable!()
                    };
                    let remaining = approvers
                        .iter()
                        .filter(|a| !approved.contains(a))
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ");
                    let timeout = deadline
                        .map(|at| format!(" · {} left", duration(at - run.now)))
                        .unwrap_or_default();
                    ("waiting", format!("needs {remaining}{timeout}"))
                }
                Phase::Done => ("done", format!("at +{}", duration(t.since))),
                Phase::Skipped => ("skipped", String::new()),
                Phase::Vetoed => ("vetoed", "Stayed on the sofa.".to_owned()),
            };
            println!("{:<width$}  {phase:<10}  {detail}", t.id);
        }
    }
    println!("\nEVENTS  /  {}", run.plan.timezone);
    let offset = if log {
        0
    } else {
        run.events.len().saturating_sub(5)
    };
    for e in &run.events[offset..] {
        let timestamp = started
            .checked_add(i64::try_from(e.at)?)
            .and_then(|v| DateTime::from_timestamp(v, 0))
            .context("timestamp out of range")?;
        println!(
            "{}  {}  {}",
            timestamp.with_timezone(&tz).format("%F %T"),
            e.step,
            e.message
        );
    }
    Ok(())
}
