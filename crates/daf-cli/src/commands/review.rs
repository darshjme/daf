//! Reusable changed-file review backed by DAF specialist orchestration.
use anyhow::Result;
use clap::Args;
use std::{path::PathBuf, sync::Arc};

#[derive(Debug, Args)]
pub struct ReviewArgs {
    /// Git working tree to snapshot (tracked changes, including staged changes).
    #[arg(long, default_value = ".")]
    pub repo: PathBuf,
    /// Commit against which to compare the working tree.
    #[arg(long, default_value = "HEAD")]
    pub base: String,
    /// Durable run directory. Reuse with identical inputs to resume.
    #[arg(long, required_unless_present = "preview")]
    pub state_dir: Option<PathBuf>,
    /// Codex executable (also supports a compatible JSONL fixture).
    #[arg(long, default_value = "codex")]
    pub provider_executable: PathBuf,
    /// Provider model; omitted uses the provider default.
    #[arg(long)]
    pub model: Option<String>,
    /// Deadline per specialist attempt in seconds.
    #[arg(long, default_value_t = 120)]
    pub timeout_secs: u64,
    /// Additional attempts per reviewer, cumulative across resumes.
    #[arg(long, default_value_t = 1)]
    pub max_retries: u32,
    /// Permit another potentially billed call after interrupted, unknown usage.
    #[arg(long)]
    pub allow_unknown_retry: bool,
    /// Plan both prompts locally and exit without reading journal state or calling a provider.
    #[arg(long, conflicts_with = "fail_on")]
    pub preview: bool,
    /// Unchanged lines retained on each side of a hunk (1..5).
    #[arg(long, default_value_t = 5)]
    pub context_lines: u8,
    /// Add matched built-in reference cards to each prompt.
    #[arg(long)]
    pub builtin_knowledge: bool,
    /// Prioritize a topic or card ID from the built-in or supplied packs. Repeatable.
    #[arg(long)]
    pub topic: Vec<String>,
    /// Use the provider configured via DAF_PROVIDER instead of Codex.
    #[arg(long, conflicts_with_all = ["model","provider_executable"])]
    pub use_provider: bool,
    /// Add reviewed local JSON cards. Selected text goes to the provider. Repeatable.
    #[arg(long)]
    pub knowledge: Vec<PathBuf>,
    /// Maximum optional card bytes per reviewer, including framing.
    #[arg(long, default_value_t = 2048)]
    pub knowledge_bytes: usize,
    /// Reject before dispatch if either complete DAF prompt exceeds this byte count.
    #[arg(long)]
    pub max_prompt_bytes: Option<usize>,
    /// Stop new calls after reported input plus output reaches this threshold or is unknown.
    #[arg(long)]
    pub stop_after_tokens: Option<u64>,
    /// During provider waits emit role, attempt and elapsed seconds to stderr.
    #[arg(long, value_parser=clap::value_parser!(u64).range(1..=1800))]
    pub heartbeat_secs: Option<u64>,
    /// Write OpenTelemetry spans for actual provider attempts to a new local file.
    #[arg(long, conflicts_with = "preview")]
    pub trace_file: Option<PathBuf>,
    /// Exit with failure on findings of this severity or higher, or an empty review.
    #[arg(long, value_name = "low|medium|high|critical")]
    pub fail_on: Option<daf_review::gate::Threshold>,
}

pub async fn exec(args: &ReviewArgs, _: &crate::Cli) -> Result<()> {
    let options = daf_review::ReviewOptions {
        repo: args.repo.clone(),
        base: args.base.clone(),
        state_dir: args.state_dir.clone().unwrap_or_default(),
        timeout_secs: args.timeout_secs,
        max_retries: args.max_retries,
        allow_unknown_retry: args.allow_unknown_retry,
    };
    fn emit(event: &daf_review::Heartbeat<'_>) {
        eprintln!(
            "DAF review waiting for {} attempt {} ({}s)",
            event.role, event.attempt, event.elapsed_secs
        );
    }
    let mut policy = daf_review::ReviewPolicy {
        context_lines: args.context_lines,
        knowledge: super::knowledge::load(
            args.builtin_knowledge || !args.topic.is_empty(),
            &args.knowledge,
        )?,
        topics: args.topic.clone(),
        knowledge_bytes: args.knowledge_bytes,
        max_prompt_bytes: args.max_prompt_bytes,
        stop_after_tokens: args.stop_after_tokens,
        heartbeat: None,
    };
    if let Some(secs) = args.heartbeat_secs {
        policy.heartbeat = Some((secs, emit));
    }
    if args.preview {
        let plan = daf_review::preview_review(&options, &policy)?;
        println!("{}", serde_json::to_string_pretty(&plan)?);
        return Ok(());
    }
    let provider: Arc<dyn daf_review::provider::ReviewProvider> = if args.use_provider {
        let mut p = crate::provider::Provider::from_env()?;
        p.limit_timeout(args.timeout_secs);
        anyhow::ensure!(
            p.label() != "offline",
            "configure DAF_PROVIDER before review"
        );
        Arc::new(p)
    } else {
        let mut provider = daf_review::provider::CodexProvider::new(
            args.repo.canonicalize()?,
            daf_review::validation::review_schema(),
        );
        provider.executable = args.provider_executable.clone();
        provider.model = args.model.clone();
        provider.timeout_secs = args.timeout_secs;
        Arc::new(provider)
    };
    let provider = Arc::new(crate::telemetry::TracedReview {
        inner: provider,
        recorder: crate::telemetry::Recorder::new(args.trace_file.as_deref())?,
    });
    let (report, plan) = daf_review::run_review_with_policy(options, provider, policy).await?;
    let mut output = serde_json::to_value(&report)?;
    output["usage_summary"] = serde_json::to_value(report.usage_summary())?;
    output["prompt_plan"] = serde_json::to_value(plan.as_ref())?;
    let gate = args
        .fail_on
        .map(|threshold| daf_review::gate::evaluate(&report, threshold));
    if let Some(gate) = &gate {
        output["gate"] = serde_json::to_value(gate)?;
    }
    println!("{}", serde_json::to_string_pretty(&output)?);
    if let Some(gate) = gate.filter(|g| !g.passed) {
        anyhow::bail!("review gate failed ({})", gate.reason);
    }
    Ok(())
}
#[async_trait::async_trait]
impl daf_review::provider::ReviewProvider for crate::provider::Provider {
    fn identity(&self) -> String {
        self.identity()
    }

    async fn execute(
        &self,
        request: daf_review::provider::ProviderRequest,
    ) -> daf_review::provider::ProviderAttempt {
        use daf_review::provider::{ProviderAttempt, Usage};
        match self.ask(&request.prompt).await {
            Ok(answer) => {
                let output = serde_json::from_str::<serde_json::Value>(&answer.text).ok();
                ProviderAttempt {
                    error: output
                        .is_none()
                        .then(|| "expected a JSON review object".into()),
                    output,
                    usage: Usage {
                        input_tokens: answer.input_tokens,
                        output_tokens: answer.output_tokens,
                        cached_input_tokens: None,
                        source: self.label(),
                    },
                    outcome_unknown: false,
                }
            }
            Err(_) => ProviderAttempt {
                output: None,
                usage: Usage::default(),
                error: Some("provider request failed".into()),
                outcome_unknown: true,
            },
        }
    }
}
