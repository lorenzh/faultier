mod display;

use anyhow::{Context, Result, ensure};
use chrono::Utc;
use clap::{Parser, Subcommand};
use faultier_config::{parse, seconds};
use faultier_core::{Input, Phase, Run};
use faultier_storage::Store;
use serde::{Deserialize, Serialize};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser)]
#[command(version, about = "Schedule a nap in YAML.")]
struct Cli {
    /// One run per directory
    #[arg(long, global = true, default_value = ".faultier")]
    state_dir: PathBuf,
    /// Print machine-readable snapshots
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check the workflow without creating a run
    Validate { file: PathBuf },
    /// Start a run. Timers keep counting after the command exits.
    Run {
        file: PathBuf,
        /// Advance to the first gate or the end, using a manual clock
        #[arg(long, conflicts_with = "manual")]
        fast: bool,
        /// Start at zero and move time only with advance
        #[arg(long)]
        manual: bool,
        /// Replace the saved run in this directory
        #[arg(long)]
        replace: bool,
        /// Refresh the dashboard every second
        #[arg(long)]
        watch: bool,
    },
    /// Reconstruct the run and show its current state
    #[command(visible_alias = "resume")]
    Status {
        #[arg(long)]
        watch: bool,
    },
    /// Advance manual time by e.g. 20m, or omit the duration to reach the next gate
    Advance { duration: Option<String> },
    /// Record an interruption and reschedule the activity
    Interrupt { step: String, reason: String },
    /// Approve a gate as a named participant
    Approve { step: String, by: String },
    /// Decline a gate and skip its dependents
    Veto { step: String, by: String },
    /// Print every event in the workflow timezone
    Log,
}

// Persist external inputs only. Replay regenerates all internal transitions
// at their original timestamps, even if a monitor was never running.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u8,
    workflow: String,
    started: i64,
    elapsed: u64,
    manual: bool,
    inputs: Vec<(u64, Input)>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if let Command::Validate { file } = &cli.cmd {
        let plan =
            parse(&std::fs::read_to_string(file).with_context(|| file.display().to_string())?)?;
        if cli.json {
            println!(
                "{}",
                serde_json::json!({"valid":true,"name":plan.name,"steps":plan.steps.len()})
            );
        } else {
            println!(
                "Valid workflow · {} · {} steps · {} timer slots",
                plan.name,
                plan.steps.len(),
                plan.concurrency
            );
        }
        return Ok(());
    }
    let watch = matches!(
        cli.cmd,
        Command::Run { watch: true, .. } | Command::Status { watch: true }
    );
    let mut cmd = cli.cmd;
    loop {
        let store = Store::open(&cli.state_dir)?;
        let now = Utc::now().timestamp();
        let mut saved = if let Command::Run {
            file,
            manual,
            fast,
            replace,
            ..
        } = &cmd
        {
            let workflow =
                std::fs::read_to_string(file).with_context(|| file.display().to_string())?;
            ensure!(
                *replace || store.load::<Journal>()?.is_none(),
                "a saved run exists. Use status, --state-dir DIR, or run --replace"
            );
            Journal {
                version: 1,
                workflow,
                started: now,
                elapsed: 0,
                manual: *manual || *fast,
                inputs: vec![],
            }
        } else {
            store
                .load::<Journal>()?
                .context("no saved run. Start with faultier run <file>")?
        };
        ensure!(saved.version == 1, "unsupported journal version");
        let plan = parse(&saved.workflow)?;
        let mut run = Run::new(&plan);
        let mut changed = matches!(cmd, Command::Run { .. });
        for (at, input) in &saved.inputs {
            run.advance(*at)?;
            run.apply(input).context("invalid saved input")?;
        }
        run.advance(saved.elapsed)?;
        if !saved.manual {
            let wall = now.saturating_sub(saved.started).max(0) as u64;
            run.advance(wall.max(run.now))?;
        }
        let input = match &cmd {
            Command::Approve { step, by } | Command::Veto { step, by } => Some(Input::Vote {
                step: step.clone(),
                by: by.clone(),
                approve: matches!(cmd, Command::Approve { .. }),
            }),
            Command::Interrupt { step, reason } => Some(Input::Interrupt {
                step: step.clone(),
                reason: reason.clone(),
            }),
            _ => None,
        };
        if let Some(input) = input {
            run.apply(&input)?;
            saved.inputs.push((run.now, input));
            changed = true;
        }
        if matches!(
            cmd,
            Command::Advance { .. } | Command::Run { fast: true, .. }
        ) {
            ensure!(
                saved.manual,
                "advance requires a run started with --manual or --fast"
            );
            if let Command::Advance { duration: Some(d) } = &cmd {
                run.advance(run.now.checked_add(seconds(d)?).context("clock overflow")?)?;
            } else {
                while !run
                    .tasks
                    .iter()
                    .any(|t| matches!(t.phase, Phase::Waiting { .. }))
                {
                    let Some(next) = run.next_change() else { break };
                    run.advance(next)?;
                }
            }
            changed = true;
        }
        if changed {
            saved.elapsed = run.now;
            store.save(&saved)?;
        }
        drop(store);
        let watching = watch && !saved.manual && run.next_change().is_some();
        let terminal = std::io::stdout().is_terminal() && !cli.json;
        if watch && terminal {
            print!("\x1b[2J\x1b[H");
        }
        display::show(
            &run,
            saved.started,
            saved.manual,
            cli.json,
            matches!(cmd, Command::Log),
        )?;
        if !watching {
            break;
        }
        std::io::stdout().flush()?;
        std::thread::sleep(Duration::from_secs(1));
        cmd = Command::Status { watch: true };
    }
    Ok(())
}
