//! Exercise the actual binary with no inherited provider or account settings.
use assert_cmd::Command;
use predicates::prelude::*;

fn daf() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_daf"));
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default());
    cmd
}

#[test]
fn offline_is_the_default_and_pipes_use_plain_text_in_both_modes() {
    let script = "/topics sql\n/kb botany\n/status\n/reset\n/exit\nmust not run\n";
    let run = |mode: &str| {
        daf()
            .arg(mode)
            .write_stdin(script)
            .assert()
            .success()
            .stderr("")
            .get_output()
            .stdout
            .clone()
    };
    let output = run("repl");
    assert_eq!(run("tui"), output);
    let text = String::from_utf8(output).unwrap();
    assert!(text.contains("postgres") && text.contains("offline") && text.contains("botany"));
    assert!(!text.contains('\x1b'));
    daf()
        .args(["ask", "ordinary question"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("offline"));
}

#[cfg(unix)]
mod bridge {
    use super::*;
    use serde_json::{Value, json};
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};

    fn fixture(root: &Path, action: &str) -> Command {
        let path = root.join("local bridge");
        fs::write(
            &path,
            format!("#!/bin/sh\nset -eu\nprompt=$(cat)\nprintf x >> \"$CALLS\"\n{action}\n"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let mut cmd = daf();
        cmd.current_dir(root)
            .env("DAF_PROVIDER", "exec")
            .env("DAF_EXEC", &path)
            .env("CALLS", root.join("calls"));
        cmd
    }

    #[test]
    fn ask_reads_stdin_and_sends_pinned_context_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut ask = fixture(
            tmp.path(),
            r#"
            case "$prompt" in
                *botany*"test question") printf 'seen' ;;
                *) exit 1 ;;
            esac"#,
        );
        let result = ask
            .args(["ask", "--format", "json", "--topic", "botany"])
            .write_stdin("test question\n")
            .assert()
            .success();
        let output: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
        assert_eq!(output["reply"], "seen");
        assert!(output["usage"].as_str().unwrap().contains("1 unmetered"));
        assert_eq!(fs::read(tmp.path().join("calls")).unwrap(), b"x");
    }

    #[test]
    fn shadow_runs_two_roles_and_reset_cannot_bypass_unknown_usage() {
        let tmp = tempfile::tempdir().unwrap();
        let mut repl = fixture(
            tmp.path(),
            r#"
            case "$prompt" in
                *"Propose a concrete solution"*) printf 'fixture proposal' ;;
                *"Independently challenge"*) printf 'fixture challenge' ;;
                *) exit 1 ;;
            esac"#,
        );
        repl.args(["repl", "--stop-after-tokens", "100"])
            .write_stdin("/shadow check these assumptions\n/reset\n/status\nretry\n")
            .assert()
            .failure()
            .stdout(predicate::str::contains("fixture proposal"))
            .stdout(predicate::str::contains("fixture challenge"))
            .stdout(predicate::str::contains("2 unmetered"))
            .stderr(predicate::str::contains("prior usage unknown"));
        assert_eq!(fs::read(tmp.path().join("calls")).unwrap(), b"xx");
    }

    #[test]
    fn review_uses_text_provider_and_resumes_without_extra_calls() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let repo = root.join("repo");
        fs::create_dir(&repo).unwrap();
        let git = |args: &[&str]| {
            Command::new("git")
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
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
        git(&["init", "--quiet", "--template="]);
        git(&["commit", "--no-gpg-sign", "--allow-empty", "-qm", "Fixture"]);
        fs::write(
            repo.join("sample.rs"),
            "fn main() { /* fixture_marker */ }\n",
        )
        .unwrap();
        git(&["add", "sample.rs"]);

        let mut review = fixture(
            root,
            r#"
            case "$prompt" in
                *fixture_marker*) printf '%s' '{"findings":[]}' ;;
                *) exit 1 ;;
            esac"#,
        );
        review.args([
            "review",
            "--repo",
            "repo",
            "--state-dir",
            "state",
            "--use-provider",
        ]);
        for _ in 0..2 {
            let result = review.assert().success();
            let output: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
            assert_eq!(output["files"], json!(["sample.rs"]));
            assert_eq!(output["completed_roles"].as_array().unwrap().len(), 2);
            assert_eq!(output["usage_summary"]["attempts_with_unknown_usage"], 2);
            assert_eq!(output["findings"], json!([]));
            assert_eq!(fs::read(root.join("calls")).unwrap(), b"xx");
        }
    }
}
#[cfg(unix)]
#[test]
fn trace_records_the_planned_waves_without_content_or_file_overwrite() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    for (cap, expected) in [("1", 1), ("2", 2)] {
        let path = dir.path().join(cap);
        let mut cmd = daf();
        cmd.env("DAF_PROVIDER", "exec")
            .env("DAF_EXEC", "/bin/cat")
            .args(["ask", "--trace-file"])
            .arg(&path)
            .args([
                "--shadow-concurrency",
                cap,
                "--stop-after-tokens",
                "100",
                "/shadow PRIVATE_INPUT",
            ]);
        // With a one-call wave, the second is denied because cat has no token meter.
        cmd.assert()
            .success()
            .stdout(predicate::str::contains("PRIVATE_INPUT"));
        let data = fs::read_to_string(&path).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        assert!(!data.contains("PRIVATE_INPUT") && !data.contains("/bin/cat"));
        let body: serde_json::Value = serde_json::from_str(&data).unwrap();
        let spans = body["resourceSpans"][0]["scopeSpans"][0]["spans"]
            .as_array()
            .unwrap();
        assert_eq!(spans.len(), expected + 1);
        let root = spans.last().unwrap();
        assert_eq!(root["name"], "daf.shadow");
        assert_eq!(root["traceId"].as_str().unwrap().len(), 32);
        for span in &spans[..expected] {
            assert_eq!(span["traceId"], root["traceId"]);
            assert_eq!(span["parentSpanId"], root["spanId"]);
            assert_eq!(span["status"]["code"], 1);
            assert_ne!(span["spanId"], root["spanId"]);
            assert_eq!(span["spanId"].as_str().unwrap().len(), 16);
        }
        cmd.assert().failure();
        assert_eq!(fs::read_to_string(path).unwrap(), data);
    }
}
#[test]
fn plan_is_local_and_bad_calls_are_traced_as_errors() {
    daf()
        .args(["ask", "/plan", "--shadow-concurrency", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Wave 2 · daf.critique"));
    let dir = tempfile::tempdir().unwrap();
    let trace = dir.path().join("trace.jsonl");
    daf()
        .args(["ask", "--trace-file"])
        .arg(&trace)
        .arg("PRIVATE_INPUT")
        .assert()
        .failure();
    let data = std::fs::read_to_string(&trace).unwrap();
    assert!(!data.contains("PRIVATE_INPUT"));
    assert_eq!(data.matches("\"code\":2").count(), 2);
}
