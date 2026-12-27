# 🦥 Faultier

*Schedule a nap in YAML.*

![Build: postponed](https://img.shields.io/badge/build-postponed-slategray)
![Coverage: one blanket](https://img.shields.io/badge/coverage-one_blanket-397860)
![Uptime: too high](https://img.shields.io/badge/uptime-too_high-c65d32)

## Quick start

Close your laptop.

<details>
<summary>Advanced setup</summary>

Close the other one.

</details>

## Sunday afternoon

Faultier is my idea of a workflow engine for Sundays. I gave the nap 20 minutes. If I go over, I roll over.

There’s no CLI. This is what I’d put in `sunday.yaml`.

```yaml
name: sunday
timezone: Europe/Berlin
maxConcurrency: 2

steps:
  - id: settle-in
    run: sofa.claim
    with:
      spot: warm

  - id: documentary
    needs: [settle-in]
    run: tv.play
    with:
      topic: deep sea
      volume: barely audible

  - id: nap
    needs: [settle-in]
    run: human.sleep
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

### Going back to work

I can start a nap on my own. To go back to work, I need two approvals. Here’s where I’d get stuck.

```console
$ faultier run sunday.yaml
13:00  INFO  Claimed sofa
13:01  INFO  Started documentary and nap
13:21  WARN  Nap exceeded budget by 1 second
13:21  INFO  Rolled over
14:48  INFO  Nap completed
14:49  INFO  Documentary completed
14:49  INFO  Waiting for 2 approvals to return to work
14:50  INFO  present_me approved "just a quick look at GitHub"
14:50  VETO  future_me attached evidence from last Sunday
14:50  INFO  Saved checkpoint for next weekend
```

## How I’d build it

| Part | What it would do |
| --- | --- |
| Rust core | Work out what I should do next and leave it at that. |
| TypeScript host | Remember why I went into the kitchen. |
| gRPC | Let me tell another machine to do nothing. |
| Storage | Save my place in the book I keep falling asleep over. |
| Two agents and a mediator | Take four rounds to pick a film, then put the squid back on. |

## Troubleshooting

### What if someone calls “Papa”?

`Papa` takes priority. If I’m asked to read the same book twice, I have to read it twice. There’s no caching.

### Can I watch the logs in tmux?

Only if you skipped the advanced setup.

### I thought of a better way to implement this while lying on the sofa.

Write it down and put the paper under the cushion. You’ll find it the next time you move.

## Contributing

Before you open a pull request, spend a weekend without working on Faultier.

If that solves your problem, close the issue.
