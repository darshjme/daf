use assert_cmd::Command;
use predicates::prelude::*;
#[test]
fn review_help_exposes_resume_controls() {
    Command::cargo_bin("daf")
        .unwrap()
        .args(["review", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--state-dir"))
        .stdout(predicate::str::contains("--allow-unknown-retry"))
        .stdout(predicate::str::contains("--provider-executable"));
}
#[test]
fn review_requires_state_directory() {
    Command::cargo_bin("daf")
        .unwrap()
        .arg("review")
        .assert()
        .failure()
        .stderr(predicate::str::contains("--state-dir"));
}
#[test]
fn review_invalid_repository_fails_before_provider() {
    let temp = tempfile::tempdir().unwrap();
    Command::cargo_bin("daf")
        .unwrap()
        .args(["review", "--repo"])
        .arg(temp.path().join("missing"))
        .arg("--state-dir")
        .arg(temp.path().join("state"))
        .arg("--provider-executable")
        .arg("must-never-be-launched")
        .assert()
        .failure();
}

#[cfg(unix)]
#[test]
fn review_previews_privately_reports_progress_and_reuses_results_across_gates() {
    use serde_json::{Value, json};
    use std::{fs, os::unix::fs::PermissionsExt};

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let repo = root.join("repo");
    let state = root.join("state");
    let provider = root.join("provider");
    let calls = root.join("calls");
    fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| {
        Command::new("git")
            .current_dir(&repo)
            .args([
                "-c",
                "user.name=Darshankumar Joshi",
                "-c",
                "user.email=darsh@darshj.ai",
            ])
            .args(args)
            .assert()
            .success();
    };
    git(&["init", "-q"]);
    fs::write(repo.join("limit.rs"), "const LIMIT: u32 = 1;\n").unwrap();
    git(&["add", "limit.rs"]);
    git(&["commit", "--no-gpg-sign", "-qm", "Fixture"]);
    fs::write(
        repo.join("limit.rs"),
        "const LIMIT: u32 = 0; // private_diff_marker\n",
    )
    .unwrap();
    let knowledge = root.join("cards.json");
    fs::write(
        &knowledge,
        json!({"version": 1, "cards": [{
            "id": "fixture", "roles": ["correctness"], "extensions": ["rs"],
            "source": "fixture", "text": "private_card_marker"
        }]})
        .to_string(),
    )
    .unwrap();
    let review = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_daf"));
        command
            .current_dir(root)
            .args(["review", "--repo"])
            .arg(&repo)
            .arg("--knowledge")
            .arg(&knowledge)
            .arg("--provider-executable")
            .arg(&provider);
        command
    };

    // Preview before either the provider executable or the journal exists.
    let private = || {
        predicate::str::contains("private_diff_marker")
            .or(predicate::str::contains("private_card_marker"))
    };
    let preview = review()
        .arg("--preview")
        .assert()
        .success()
        .stdout(private().not())
        .stderr(private().not());
    let plan: Value = serde_json::from_slice(&preview.get_output().stdout).unwrap();
    assert_eq!(plan["changed_files"], 1);
    assert_eq!(plan["roles"]["correctness"]["selected"], json!(["fixture"]));
    assert!(!state.exists());

    fs::write(
        &provider,
        r#"#!/usr/bin/env python3
import json, pathlib, sys, time
with pathlib.Path(__file__).with_name("calls").open("a") as log:
    log.write("call\n")
findings = []
if "private_card_marker" in sys.stdin.read():
    time.sleep(1.3)
    findings.append(dict(path="limit.rs", line=1, severity="high",
                         title="Zero limit", body="The new limit disables all requests."))
message = dict(type="agent_message", text=json.dumps(dict(findings=findings)))
print(json.dumps(dict(type="item.completed", item=message)))
print(json.dumps(dict(type="turn.completed", usage=dict(input_tokens=40, output_tokens=10))))
"#,
    )
    .unwrap();
    fs::set_permissions(&provider, fs::Permissions::from_mode(0o700)).unwrap();
    let run = |threshold: &str| {
        review()
            .arg("--state-dir")
            .arg(&state)
            .args(["--heartbeat-secs", "1", "--fail-on", threshold])
            .assert()
    };
    let waiting = predicate::str::contains("DAF review waiting for correctness attempt 1 (");
    let blocked = run("high").failure().stderr(waiting.clone());
    let first: Value = serde_json::from_slice(&blocked.get_output().stdout).unwrap();
    assert_eq!(first["prompt_plan"], plan);
    assert_eq!(
        first["gate"],
        json!({
            "threshold": "high", "passed": false, "blocking_findings": 1, "reason": "blocking_findings"
        })
    );
    assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 2);

    let resumed = run("critical").success().stderr(waiting.not());
    let second: Value = serde_json::from_slice(&resumed.get_output().stdout).unwrap();
    assert_eq!(
        second["gate"],
        json!({
            "threshold": "critical", "passed": true, "blocking_findings": 0, "reason": "passed"
        })
    );
    assert_eq!(second["attempts"], first["attempts"]);
    assert_eq!(second["findings"], first["findings"]);
    assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 2);
}
