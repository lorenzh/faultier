# 🦥 Faultier

*Schedule a nap in YAML.*

[![CI](https://github.com/lorenzh/faultier/actions/workflows/ci.yml/badge.svg)](https://github.com/lorenzh/faultier/actions/workflows/ci.yml)
![Coverage: one blanket](https://img.shields.io/badge/coverage-one_blanket-397860)
![Uptime: too high](https://img.shields.io/badge/uptime-too_high-c65d32)

## Quick start

Close your laptop.

<details>
<summary>Advanced setup</summary>

Close the other one.

</details>

## Run it

I gave the nap 20 minutes. If I go over, I roll over.

[Download Faultier for Windows, Linux or macOS](https://github.com/lorenzh/faultier/releases/latest). Choose `x86_64` for Intel or AMD and `aarch64` for Arm, including Apple silicon.

Extract the archive and open a terminal in the folder with the executable. Use `./faultier` on Linux and macOS or `.\faultier.exe` in PowerShell.

To build from source, install stable Rust and run this from the repository root.

```sh
cargo install --locked --path crates/cli
```

With Faultier on your PATH, try the Sunday workflow.

```sh
faultier validate examples/sunday.yaml
faultier run examples/sunday.yaml --fast
```

I use `--fast` to skip straight to the first decision. It saves me an hour and 49 minutes.

```text
FAULTIER  /  sunday  /  waiting  /  manual  +01:49:00
[===============     ]  3/4 settled  ·  0/2 timers

ACTIVITY        STATE       DETAIL
settle-in       done        at +00:01:00
documentary     done        at +01:49:00
nap             done        at +01:48:00
return-to-work  waiting     needs present_me, future_me
```

I can start a nap on my own. To go back to work, I need two approvals.

```sh
faultier approve return-to-work present_me
faultier veto return-to-work future_me
faultier log
```

My future self remembers what happened the last time I opened GitHub for five minutes.

## Sunday afternoon

Faultier is my idea of a workflow engine for Sundays. It runs local timers, records decisions and picks up where I left off when I reopen the laptop.

Here’s [the workflow](examples/sunday.yaml).

```yaml
name: sunday
timezone: Europe/Berlin
maxConcurrency: 2

steps:
  - id: settle-in
    run: sofa.claim
    duration: 1m
    with:
      spot: warm

  - id: documentary
    needs: [settle-in]
    run: tv.play
    duration: 108m
    with:
      topic: deep sea
      volume: barely audible

  - id: nap
    needs: [settle-in]
    run: human.sleep
    duration: 107m
    budget: 20m
    onBudgetExceeded: roll_over
    retry:
      on: [doorbell]
      backoff: 5m

  - id: return-to-work
    needs: [documentary, nap]
    gate:
      approvers: [present_me, future_me]
      require: all
      onTimeout: stay_on_sofa
```

I put on a documentary about squid and fall asleep. If the doorbell rings, I retry the nap. The squid carries on.

```sh
faultier run examples/sunday.yaml --manual --replace
faultier advance 1m
faultier interrupt nap doorbell
faultier advance 5m
faultier status
```

The nap is on its second attempt. The documentary is still on its first.

## Watch a run

For a shorter break, try [the eight second example](examples/break.yaml).

```sh
faultier run examples/break.yaml --watch --state-dir .faultier/break
```

Without `--fast` or `--manual`, Faultier uses the system clock. Close the terminal and run `faultier status` later. No background process has to stay awake.

Each directory holds one run. The default is `.faultier`. Use the same `--state-dir` on later commands. `--replace` overwrites that directory’s saved run.

See the [command and workflow reference](docs/workflows.md) for timeouts, retries, JSON output and the limits of sofa automation.

## How it works

| Crate | Job |
| --- | --- |
| [faultier-core](crates/core) | Decides which activities can start and when to roll over. |
| [faultier-config](crates/config) | Checks the YAML and catches dependency cycles before I sit down. |
| [faultier-storage](crates/storage) | Locks the run and saves a journal on disk. |
| [faultier](crates/cli) | Reads the clock, replays the journal and draws the dashboard. |

## Troubleshooting

### What if someone calls “Papa”?

`Papa` takes priority. If I’m asked to read the same book twice, I have to read it twice. There’s no caching.

### Can I watch the logs in tmux?

Run `faultier status --watch` in a second pane. This assumes you skipped the advanced setup.

### I thought of a better way to implement this while lying on the sofa.

Write it down and put the paper under the cushion. You’ll find it the next time you move.

## Roadmap

[v0.1.0](https://github.com/lorenzh/faultier/releases/tag/v0.1.0) was an accident. I meant to write a README. I shipped six binaries.

All remaining releases are confirmed. I’ll start on v0.2.0 next weekend.

| Version | What I’ll add |
| --- | --- |
| v0.2.0 | Resume a nap on a different sofa. |
| v0.3.0 | Enforce quiet hours across the household. |
| v0.4.0 | Track the mean time between responsibilities. |
| v0.5.0 | Prevent two people from claiming the same spot on the sofa. |
| v0.6.0 | Let two agents agree on a film before I wake up. |
| v0.7.0 | Schedule naps on Kubernetes. |
| v1.0.0 | Guarantee backward compatibility with the original sofa. |

“Next weekend” is relative to the day you read this.

## Contributing

Run `cargo test --workspace --locked` and `cargo fmt --all --check`.

Before you open a pull request, spend a weekend without working on Faultier.

If that solves your problem, close the issue.
