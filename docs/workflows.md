# Running a workflow

Faultier schedules local timers. You claim the sofa, put on the film and tell Faultier if the doorbell rings. It never executes shell commands from YAML.

## Clocks

| Command | What happens |
| --- | --- |
| `faultier validate FILE` | Check the YAML without writing a run. |
| `faultier run FILE` | Start at zero and return a snapshot. Later commands catch up using the system clock. |
| `faultier run FILE --watch` | Refresh once a second until no timed transition remains. Ctrl+C closes the display. |
| `faultier run FILE --manual` | Start at zero and wait for you to advance the clock. |
| `faultier run FILE --fast` | Start a manual run and advance to the first open gate or the end. |
| `faultier advance 20m` | Move a manual clock forward, including past a gate deadline. |
| `faultier advance` | Stop at the next open gate or the end. If a gate is already open, time stays put. |
| `faultier status` or `faultier resume` | Reload the saved workflow and show the dashboard. Both accept `--watch`. |
| `faultier log` | Print all transitions in order. The dashboard shows the last five. |
| `faultier interrupt nap doorbell` | Stop the running attempt and apply its retry policy. |
| `faultier approve STEP NAME` | Record one vote. |
| `faultier veto STEP NAME` | Decline the gate and skip activities that depend on it. |

Add `--json` to any command for machine-readable output. A watch prints one JSON object per refresh. The log returns an array. Times are seconds from the start except `started`, which is a Unix timestamp.

A successful command exits with zero, including a veto. Read `status` for the outcome. It can be `running`, `waiting`, `complete` or `staying_on_sofa`. A rejected command exits with a nonzero status.

## Writing a plan

Start with [sunday.yaml](../examples/sunday.yaml). Each plan needs a `name` and 1 to 256 `steps`. The optional `timezone` controls log timestamps and defaults to UTC. The clock measures elapsed seconds across daylight saving changes.

Give each step a unique `id` and either a `run` or a `gate`. IDs, approver names and interruption names accept up to 64 ASCII letters, digits, underscores and hyphens. A hyphen can’t come first.

List dependencies in `needs`. All must finish successfully. Steps can refer to later entries. When several timers are ready, the first one in the file gets the first free slot. `maxConcurrency` limits running timers to 1 through 256 and defaults to 1. Approvals and retries waiting for their backoff use no slots.

### Timers

| Activity | Default duration | Optional labels under `with` |
| --- | --- | --- |
| `sofa.claim` | 1m | `spot` |
| `tv.play` | 108m | `topic`, `volume` |
| `human.sleep` | 107m | None |
| `rest.wait` | Set a duration | None |

Use `duration` to change any timer. Durations take one positive whole number and one suffix, `s`, `m`, `h` or `d`, up to 365 days. Labels appear in the event log.

A `budget` is a reminder. If the timer is still running at that point, `roll_over` logs one event and keeps the original end time. It’s the only supported value for `onBudgetExceeded` and the default.

### Interruptions

```yaml
retry:
  on: [doorbell]
  backoff: 5m
  attempts: 2
```

The first attempt counts. Without `attempts`, retries are unlimited. After the backoff, the timer competes for a slot again and restarts with a fresh budget. Faultier rejects an unknown interruption or an exhausted retry request and leaves the current timer running.

### Approvals

```yaml
gate:
  approvers: [present_me, future_me]
  require: all
  timeout: 30m
  onTimeout: stay_on_sofa
```

Every listed name must approve once. A veto or an expired deadline skips dependent steps. Independent activities carry on. A deadline wins a tie with a vote. Without `timeout`, the gate waits indefinitely.

Names are local labels. Anyone who can write the journal can vote as either participant. Keep the two of you on speaking terms.

## Saving and replaying

Use `--state-dir DIR` to keep runs separate. Faultier stores the original YAML, clock settings and accepted inputs in `DIR/run.json`. Changes to the YAML file affect the next run. Each update takes a file lock, writes a temporary file and replaces the journal.

The state directory defaults to `.faultier`. Keep it on a local disk. The journal is plain text, so keep secrets out of the workflow. To start over, pass `--replace` to `run`.
