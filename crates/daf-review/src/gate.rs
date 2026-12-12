//! Opt-in policy for a validated changed-file review. Evaluating a new
//! threshold requires no additional provider calls.
use crate::{ReviewReport, core::ROLES};
use serde::Serialize;
use std::str::FromStr;

pub use crate::validation::Severity as Threshold;

impl FromStr for Threshold {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        serde_json::from_value(serde_json::Value::String(value.into()))
            .map_err(|_| "expected low, medium, high or critical".into())
    }
}

impl Threshold {
    fn rank(self) -> u8 {
        match self {
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 3,
            Self::Critical => 4,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Gate {
    pub threshold: Threshold,
    pub passed: bool,
    pub blocking_findings: usize,
    pub reason: &'static str,
}

/// Require a nonempty snapshot and successful receipts for every reviewer.
/// A passing result cannot establish that the reviewers found every defect.
pub fn evaluate(report: &ReviewReport, threshold: Threshold) -> Gate {
    let blocking_findings = report
        .findings
        .iter()
        .filter(|f| f.severity.rank() >= threshold.rank())
        .count();
    let complete = report.completed_roles.len() == ROLES.len()
        && ROLES.iter().all(|&role| {
            let mut attempts = report.attempts.iter().rev().filter(|a| a.role == role);
            report.completed_roles.iter().any(|r| r == role)
                && attempts.next().is_some_and(|a| a.status == "succeeded")
                && attempts
                    .all(|a| matches!(a.status.as_str(), "invalid" | "failed" | "interrupted"))
        })
        && report
            .attempts
            .iter()
            .all(|a| ROLES.contains(&a.role.as_str()));
    let (passed, reason) = if report.files.is_empty() {
        (false, "no_changed_files")
    } else if !complete {
        (false, "incomplete_review")
    } else if blocking_findings > 0 {
        (false, "blocking_findings")
    } else {
        (true, "passed")
    };
    Gate {
        threshold,
        passed,
        blocking_findings,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attempt, validation::Finding};

    fn report() -> ReviewReport {
        ReviewReport {
            workflow_version: 1,
            provider_identity: "fixture".into(),
            fingerprint: "snapshot".into(),
            files: vec!["test.rs".into()],
            findings: vec![],
            completed_roles: ROLES.map(String::from).into(),
            attempts: ROLES
                .map(|role| Attempt {
                    role: role.into(),
                    number: 1,
                    status: "succeeded".into(),
                    usage: Default::default(),
                    error: None,
                })
                .into(),
        }
    }

    #[test]
    fn threshold_includes_equal_and_higher_severities() {
        let mut input = report();
        for (index, name) in ["low", "medium", "high", "critical"]
            .into_iter()
            .enumerate()
        {
            let severity = name.parse().unwrap();
            input.findings.push(Finding {
                path: "test.rs".into(),
                line: 1,
                severity,
                title: name.into(),
                body: "Example".into(),
            });
            let gate = evaluate(&input, severity);
            assert_eq!(gate.blocking_findings, 1);
            assert!(!gate.passed);
            assert_eq!(gate.reason, "blocking_findings");
            assert_eq!(serde_json::to_value(gate).unwrap()["threshold"], name);
            assert_eq!(
                evaluate(&input, Threshold::Low).blocking_findings,
                index + 1
            );
            assert_eq!(evaluate(&input, Threshold::Critical).passed, index < 3);
        }
    }

    #[test]
    fn unknown_severity_is_rejected_before_policy_evaluation() {
        assert!("urgent".parse::<Threshold>().is_err());
        let mut value = serde_json::to_value(report()).unwrap();
        value["findings"] = serde_json::json!([{
            "path":"test.rs", "line":1, "severity":"urgent", "title":"Issue", "body":"Example"
        }]);
        assert!(serde_json::from_value::<ReviewReport>(value).is_err());
    }

    #[test]
    fn empty_and_incomplete_reviews_cannot_pass() {
        let mut empty = report();
        empty.files.clear();
        let gate = evaluate(&empty, Threshold::Critical);
        assert!(!gate.passed);
        assert_eq!(gate.reason, "no_changed_files");
        let mut partial = report();
        partial.completed_roles[1] = partial.completed_roles[0].clone();
        assert!(!evaluate(&partial, Threshold::Critical).passed);
        let mut missing = report();
        missing.attempts.pop();
        let gate = evaluate(&missing, Threshold::Critical);
        assert!(!gate.passed);
        assert_eq!(gate.reason, "incomplete_review");
    }

    #[test]
    fn retry_must_end_in_success() {
        let mut input = report();
        let mut retry = input.attempts[0].clone();
        retry.number = 2;
        input.attempts[0].status = "invalid".into();
        assert!(!evaluate(&input, Threshold::Low).passed);
        input.attempts.push(retry);
        assert!(evaluate(&input, Threshold::Low).passed);
    }
}
