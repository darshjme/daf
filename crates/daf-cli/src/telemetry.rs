//! Opt-in OTLP/JSON file output. Emit only allowlisted names and numeric counts.
//! Spans belong to one provider batch. No prompt, model, URL, path or error string.
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    path::Path,
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[derive(Clone, Default)]
pub(crate) struct Recorder(Option<Arc<Mutex<File>>>);

impl Recorder {
    pub fn new(path: Option<&Path>) -> Result<Self> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(path)
            .context("choose a new trace file in a private directory")?;
        Ok(Self(Some(Arc::new(Mutex::new(file)))))
    }

    pub fn batch(&self, name: &'static str) -> Batch {
        Batch(self.0.as_ref().map(|file| {
            Active {
                file: file.clone(),
                trace_id: Uuid::new_v4().simple().to_string(),
                parent: span_id(),
                name,
                origin: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
                start: Instant::now(),
                spans: Mutex::new(Vec::new()),
            }
        }))
    }
}

fn span_id() -> String {
    Uuid::new_v4().simple().to_string()[16..].to_owned()
}

struct Active {
    file: Arc<Mutex<File>>,
    trace_id: String,
    parent: String,
    name: &'static str,
    origin: u128,
    start: Instant,
    spans: Mutex<Vec<Value>>,
}

pub(crate) struct Batch(Option<Active>);
pub(crate) struct Call<'a> {
    batch: Option<&'a Active>,
    name: &'static str,
    bytes: usize,
    start: u128,
}

impl Batch {
    pub fn call(&self, name: &'static str, bytes: usize) -> Call<'_> {
        Call {
            batch: self.0.as_ref(),
            name,
            bytes,
            start: self
                .0
                .as_ref()
                .map_or(0, |a| a.origin + a.start.elapsed().as_nanos()),
        }
    }
}

fn count(key: &str, value: u64) -> Value {
    json!({"key":key,"value":{"intValue":value.min(i64::MAX as u64).to_string()}})
}

impl Call<'_> {
    pub fn finish(mut self, ok: bool, input: Option<u64>, output: Option<u64>) {
        self.record(ok, input, output);
    }
    fn record(&mut self, ok: bool, input: Option<u64>, output: Option<u64>) {
        let Some(a) = self.batch.take() else { return };
        let end = a.origin + a.start.elapsed().as_nanos();
        let mut attrs = vec![count("daf.prompt.bytes", self.bytes as u64)];
        for (key, value) in [
            ("gen_ai.usage.input_tokens", input),
            ("gen_ai.usage.output_tokens", output),
        ] {
            if let Some(n) = value {
                attrs.push(count(key, n));
            }
        }
        let mut spans = a.spans.lock().unwrap_or_else(|p| p.into_inner());
        spans.push(json!({
            "traceId":a.trace_id, "spanId":span_id(), "parentSpanId":a.parent,
            "name":self.name,"kind":3, "startTimeUnixNano":self.start.to_string(), "endTimeUnixNano":end.to_string(),
            "attributes":attrs, "status":{"code":if ok {1} else {2}}
        }));
    }
}
impl Drop for Call<'_> {
    fn drop(&mut self) {
        self.record(false, None, None);
    }
}
impl Drop for Active {
    fn drop(&mut self) {
        use std::io::Write;
        let end = self.origin + self.start.elapsed().as_nanos();
        let spans = self.spans.get_mut().unwrap_or_else(|p| p.into_inner());
        let failed = spans.iter().any(|span| span["status"]["code"] == 2);
        spans.push(json!({
            "traceId":self.trace_id,"spanId":self.parent, "name":self.name,"kind":1,
            "startTimeUnixNano":self.origin.to_string(),"endTimeUnixNano":end.to_string(),
            "status":{"code":if failed {2} else {1}}
        }));
        let export = json!({"resourceSpans":[{
            "resource":{"attributes":[{"key":"service.name","value":{"stringValue":"daf"}}]},
            "scopeSpans":[{"scope":{"name":"daf.cli"},"spans":spans}]
        }]});
        if writeln!(
            self.file.lock().unwrap_or_else(|p| p.into_inner()),
            "{export}"
        )
        .is_err()
        {
            eprintln!("DAF could not write telemetry. Check free space and file access.");
        }
    }
}

pub(crate) struct TracedReview {
    pub inner: Arc<dyn daf_review::provider::ReviewProvider>,
    pub recorder: Recorder,
}

#[async_trait::async_trait]
impl daf_review::provider::ReviewProvider for TracedReview {
    fn identity(&self) -> String {
        self.inner.identity()
    }
    async fn execute(
        &self,
        request: daf_review::provider::ProviderRequest,
    ) -> daf_review::provider::ProviderAttempt {
        let batch = self.recorder.batch("daf.review.attempt");
        let name = match request.role.as_str() {
            "security" => "daf.security",
            "correctness" => "daf.correctness",
            _ => "daf.reviewer",
        };
        let call = batch.call(name, request.prompt.len());
        let response = self.inner.execute(request).await;
        call.finish(
            response.error.is_none() && response.output.is_some() && !response.outcome_unknown,
            response.usage.input_tokens,
            response.usage.output_tokens,
        );
        response
    }
}
