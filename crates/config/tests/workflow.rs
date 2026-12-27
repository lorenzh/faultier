use faultier_config::{parse, seconds};
use faultier_core::{Input, Phase, Run};

const SUNDAY: &str = include_str!("../../../examples/sunday.yaml");

#[test]
fn validate_before_starting() {
    for step in [
        "{id: a, run: unknown}",
        "{id: a, run: rest.wait}",
        "{id: a, run: human.sleep, duration: 0s}",
        "{id: a, run: human.sleep, typo: value}",
        "{id: a, run: human.sleep, with: {volume: loud}}",
        "{id: a, run: human.sleep, needs: [missing]}",
        "{id: a, run: human.sleep, needs: [a]}",
        "{id: a, run: human.sleep, needs: [b]}, {id: b, run: tv.play, needs: [a]}",
        "{id: a, run: tv.play}, {id: a, run: tv.play}",
        "{id: a, gate: {approvers: []}}",
        "{id: a, gate: {approvers: [me, me]}}",
        "{id: a, gate: {approvers: [me]}, run: sofa.claim}",
        "{id: a, run: tv.play, retry: {on: [], backoff: 5s}}",
        "{id: a, run: tv.play, onBudgetExceeded: roll_over}",
    ] {
        assert!(
            parse(&format!("name: test\nsteps: [{step}]")).is_err(),
            "{step}"
        );
    }
    for (from, to) in [
        ("Europe/Berlin", "Imaginary/City"),
        ("maxConcurrency: 2", "maxConcurrency: 0"),
        ("require: all", "require: one"),
        ("roll_over", "go_back_to_work"),
    ] {
        assert!(parse(&SUNDAY.replace(from, to)).is_err(), "{to}");
    }
}

#[test]
fn durations_are_positive_whole_units() {
    for bad in [
        "",
        "0d",
        "2.5m",
        "-20m",
        "20",
        "1ms",
        "366d",
        "18446744073709551615h",
    ] {
        assert!(seconds(bad).is_err());
    }
    assert_eq!(seconds("1d").unwrap(), 86400);
}

#[test]
fn nap_rolls_over_once_and_join_waits_for_both() {
    let p = parse(SUNDAY).unwrap();
    let mut r = Run::new(&p);
    r.advance(60).unwrap();
    assert_eq!(r.tasks[1].since, 60);
    assert_eq!(r.tasks[2].since, 60);
    r.advance(6480).unwrap();
    assert_eq!(r.tasks[2].phase, Phase::Done);
    assert_eq!(r.tasks[3].phase, Phase::Pending);
    let events: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.message.contains("Rolled over"))
        .map(|e| e.at)
        .collect();
    assert_eq!(events, [1260]);
    r.advance(6540).unwrap();
    assert_eq!(r.status(), "waiting");
    assert!(r.advance(6000).is_err());
}

#[test]
fn jump_and_tick_produce_the_same_events() {
    let p = parse(SUNDAY).unwrap();
    let mut jump = Run::new(&p);
    let mut tick = Run::new(&p);
    jump.advance(10000).unwrap();
    for at in 1..=10000 {
        tick.advance(at).unwrap();
    }
    let history = |r: &Run| {
        r.events
            .iter()
            .map(|e| (e.at, e.step.clone(), e.message.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(history(&jump), history(&tick));
}

#[test]
fn a_retry_releases_its_slot_and_obeys_the_limit() {
    let p = parse(
        "name: serial
steps:
  - id: nap
    run: human.sleep
    duration: 10m
    retry: {on: [doorbell], backoff: 5m, attempts: 2}
  - {id: film, run: tv.play, duration: 6m}",
    )
    .unwrap();
    let mut r = Run::new(&p);
    assert_eq!(r.tasks[1].phase, Phase::Pending);
    let bell = Input::Interrupt {
        step: "nap".into(),
        reason: "doorbell".into(),
    };
    r.apply(&bell).unwrap();
    r.advance(300).unwrap();
    assert_eq!(r.tasks[0].phase, Phase::Pending);
    r.advance(360).unwrap();
    assert_eq!(r.tasks[0].attempts, 2);
    assert!(r.apply(&bell).is_err());
    r.advance(960).unwrap();
    assert_eq!(r.status(), "complete");
}

#[test]
fn timeout_skips_only_dependents_including_forward_references() {
    let p = parse(
        "name: monday
steps:
  - {id: last, run: sofa.claim, needs: [middle]}
  - {id: middle, run: sofa.claim, needs: [gate]}
  - {id: gate, gate: {approvers: [me], timeout: 1m}}
  - {id: independent, run: rest.wait, duration: 90s}",
    )
    .unwrap();
    let mut r = Run::new(&p);
    r.advance(60).unwrap();
    assert_eq!(r.status(), "running");
    assert_eq!(r.tasks[0].phase, Phase::Skipped);
    assert_eq!(r.tasks[2].phase, Phase::Vetoed);
    r.advance(90).unwrap();
    assert_eq!(r.status(), "staying_on_sofa");
    assert_eq!(r.tasks[3].phase, Phase::Done);
}
