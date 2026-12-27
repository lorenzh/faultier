use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::{TempDir, tempdir};

const SUNDAY: &str = include_str!("../../../examples/sunday.yaml");

fn fixture() -> TempDir {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("sunday.yaml"), SUNDAY).unwrap();
    dir
}

fn cli(dir: &TempDir, args: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_faultier"));
    cmd.current_dir(dir.path())
        .arg("--json")
        .args(args.split_whitespace());
    cmd
}

fn ok(dir: &TempDir, args: &str) -> Value {
    let out = cli(dir, args).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn fails(dir: &TempDir, args: &str) {
    let out = cli(dir, args).output().unwrap();
    assert!(!out.status.success(), "{args}");
    assert!(!out.stderr.is_empty());
}

#[test]
fn validate_is_read_only() {
    let dir = fixture();
    assert_eq!(ok(&dir, "validate sunday.yaml")["steps"], 4);
    assert!(!dir.path().join(".faultier").exists());
}

#[test]
fn resuming_uses_saved_yaml_and_replays_interruption() {
    let dir = fixture();
    ok(&dir, "run sunday.yaml --manual");
    fs::remove_file(dir.path().join("sunday.yaml")).unwrap();
    ok(&dir, "advance 1m");
    fails(&dir, "interrupt nap email");
    ok(&dir, "interrupt nap doorbell");
    let retry = ok(&dir, "resume");
    assert_eq!(retry["steps"][2]["at"], 360);
    assert_eq!(retry["steps"][1]["state"], "running");
    assert_eq!(ok(&dir, "advance 5m")["steps"][2]["attempts"], 2);
    assert_eq!(ok(&dir, "advance")["elapsed"], 6780);
    assert_eq!(
        ok(&dir, "log").as_array().unwrap().last().unwrap()["step"],
        "return-to-work"
    );
}

#[test]
fn votes_persist_and_invalid_writes_are_rejected() {
    let dir = fixture();
    let snap = ok(&dir, "run sunday.yaml --fast");
    assert_eq!(snap["elapsed"], 6540);
    assert_eq!(snap["status"], "waiting");
    fails(&dir, "run sunday.yaml");
    fails(&dir, "approve return-to-work stranger");
    ok(&dir, "approve return-to-work present_me");
    fails(&dir, "approve return-to-work present_me");
    assert_eq!(ok(&dir, "status")["status"], "waiting");
    let result = ok(&dir, "veto return-to-work future_me");
    assert_eq!(result["status"], "staying_on_sofa");
    fails(&dir, "approve return-to-work future_me");
    assert_eq!(ok(&dir, "resume"), result);
    assert_eq!(ok(&dir, "run sunday.yaml --replace --manual")["elapsed"], 0);
}

#[test]
fn concurrent_votes_do_not_overwrite_each_other() {
    use std::process::Stdio;
    let dir = fixture();
    ok(&dir, "run sunday.yaml --fast");
    let spawn = |who: &str| {
        cli(&dir, &format!("approve return-to-work {who}"))
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut a = spawn("present_me");
    let mut b = spawn("future_me");
    assert!(a.wait().unwrap().success());
    assert!(b.wait().unwrap().success());
    assert_eq!(ok(&dir, "status")["status"], "complete");
}

#[test]
fn failed_replacement_preserves_the_saved_run() {
    let dir = fixture();
    let run = ok(&dir, "run sunday.yaml --manual");
    fs::write(dir.path().join("sunday.yaml"), "name: invalid").unwrap();
    fails(&dir, "run sunday.yaml --replace");
    assert_eq!(ok(&dir, "status"), run);
    let path = dir.path().join(".faultier/run.json");
    fs::write(&path, "{").unwrap();
    fails(&dir, "status");
    assert_eq!(fs::read_to_string(path).unwrap(), "{");
}

#[test]
fn live_timers_catch_up_after_exit() {
    let dir = fixture();
    ok(&dir, "run sunday.yaml");
    fails(&dir, "advance 1m");
    let path = dir.path().join(".faultier/run.json");
    let mut journal: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    journal["started"] = Value::from(1_700_000_000);
    fs::write(path, serde_json::to_vec(&journal).unwrap()).unwrap();
    assert_eq!(ok(&dir, "resume")["status"], "waiting");
}

#[test]
fn dashboard_matches_the_documented_example() {
    let dir = fixture();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_faultier"));
    let out = cmd
        .current_dir(dir.path())
        .args(["run", "sunday.yaml", "--fast"])
        .output()
        .unwrap();
    let dashboard = String::from_utf8(out.stdout).unwrap();
    assert!(dashboard.contains("3/4 settled"));
    assert!(dashboard.contains("needs present_me, future_me"));
    assert!(dashboard.contains("Budget reached. Rolled over."));
    assert!(!dashboard.contains('\x1b'));
    let readme = include_str!("../../../README.md");
    let example = readme
        .lines()
        .skip_while(|line| *line != "```yaml")
        .skip(1)
        .take_while(|line| *line != "```");
    assert_eq!(
        example.collect::<Vec<_>>(),
        SUNDAY.lines().collect::<Vec<_>>()
    );
}
