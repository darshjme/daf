//! Limits apply to DAF's contribution to the prompt and to *future* attempts.
//! The provider can add framing, consume tokens or fail before reporting usage.
use crate::{ReviewReport, context::KnowledgeBase};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::BTreeMap;

pub type HeartbeatSink = fn(&Heartbeat<'_>);

#[derive(Clone, Debug)]
pub struct ReviewPolicy {
    /// Unchanged lines on each side of a Git hunk. Changed lines are never cut.
    pub context_lines: u8,
    pub knowledge: Option<KnowledgeBase>,
    pub topics: Vec<String>,
    pub knowledge_bytes: usize,
    /// Reject the entire review before dispatch if either required prompt is too large.
    pub max_prompt_bytes: Option<usize>,
    /// Close admission once observed input plus output reaches this threshold.
    pub stop_after_tokens: Option<u64>,
    /// Optional progress sink (period in seconds, callback). No inference or retries.
    pub heartbeat: Option<(u64, HeartbeatSink)>,
}

impl Default for ReviewPolicy {
    fn default() -> Self {
        Self {
            context_lines: 5,
            knowledge: None,
            topics: Vec::new(),
            knowledge_bytes: 2048,
            max_prompt_bytes: None,
            stop_after_tokens: None,
            heartbeat: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Heartbeat<'a> {
    pub role: &'a str,
    pub attempt: u32,
    pub elapsed_secs: u64,
}

#[derive(Debug, Serialize)]
pub struct PromptPlan {
    pub context_lines: u8,
    pub changed_files: usize,
    pub diff_bytes: usize,
    pub roles: BTreeMap<String, RolePrompt>,
}

#[derive(Debug, Serialize)]
pub struct RolePrompt {
    pub prompt_bytes: usize,
    pub knowledge_bytes: usize,
    pub selected: Vec<String>,
    pub omitted: usize,
    // Rust clients can tokenize locally. CLI reports never dump code or memory text.
    #[serde(skip)]
    pub prompt: String,
}

impl ReviewPolicy {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            (1..=5).contains(&self.context_lines),
            "context lines must be in 1..=5"
        );
        ensure!(
            self.knowledge_bytes <= 65_536,
            "knowledge exceeds 64 KiB budget"
        );
        ensure!(
            !matches!(self.heartbeat, Some((0, _))),
            "heartbeat interval must be positive"
        );
        if !self.topics.is_empty() {
            self.knowledge
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("topics require knowledge"))?
                .validate_topics(&self.topics)?;
        }
        Ok(())
    }

    pub(crate) fn admit(&self, report: &ReviewReport) -> Result<()> {
        if let Some(limit) = self.stop_after_tokens {
            let mut used = 0u128;
            for attempt in &report.attempts {
                let (Some(input), Some(output)) =
                    (attempt.usage.input_tokens, attempt.usage.output_tokens)
                else {
                    anyhow::bail!("token threshold active and prior input/output usage unknown");
                };
                ensure!(
                    input != 0 || output != 0,
                    "token threshold active and prior usage unknown (empty meter)"
                );
                used += u128::from(input) + u128::from(output);
            }
            ensure!(
                used < u128::from(limit),
                "token threshold reached ({used} >= {limit})"
            );
        }
        Ok(())
    }
}
