//! One non-streaming, text-only call. Only the local process configures transport credentials.
//! Configuration is local. The API surface deliberately accepts only a prompt.
use anyhow::{Result, anyhow, bail, ensure};
use reqwest::{
    Client, Url,
    header::{HeaderMap, HeaderName, HeaderValue},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};

const MAX_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
pub struct Answer {
    pub text: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Clone)]
pub struct Provider {
    transport: Transport,
    timeout: Duration,
}

#[derive(Clone)]
enum Transport {
    Offline,
    Http(Box<Http>),
    Exec {
        path: PathBuf,
        fingerprint: blake3::Hash,
        model: Option<String>,
    },
}

#[derive(Clone)]
struct Http {
    api: Api,
    model: String,
    endpoint: Url,
    client: Client,
    auth: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Api {
    Chat,
    Responses,
    Anthropic,
    Gemini,
}

impl Provider {
    pub fn from_env() -> Result<Self> {
        // Never silently fall back to a hosted endpoint after a malformed override.
        let invalid = std::cell::Cell::new(false);
        let configured = Self::configure(|key| match std::env::var(key) {
            Ok(s) => Some(s),
            Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => {
                invalid.set(true);
                None
            }
        });
        ensure!(!invalid.get(), "provider settings must be valid UTF-8");
        configured
    }

    fn configure(get: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let provider = get("DAF_PROVIDER");
        let transport = match provider.as_deref().unwrap_or("offline") {
            "offline" => Transport::Offline,
            "exec" => {
                let path = PathBuf::from(get("DAF_EXEC").unwrap_or_default());
                ensure!(
                    path.is_absolute() && path.is_file(),
                    "set DAF_EXEC to an absolute executable file"
                );
                let mut hash = blake3::Hasher::new();
                std::fs::File::open(&path)
                    .and_then(|file| hash.update_reader(file))
                    .map_err(|_| anyhow!("cannot fingerprint DAF_EXEC"))?;
                Transport::Exec {
                    path,
                    fingerprint: hash.finalize(),
                    model: get("DAF_MODEL"),
                }
            }
            name => {
                let api = match name {
                    "openai" => Api::Chat,
                    "responses" => Api::Responses,
                    "anthropic" => Api::Anthropic,
                    "gemini" => Api::Gemini,
                    _ => bail!("unknown DAF_PROVIDER"),
                };
                Transport::Http(Box::new(Http::new(api, &get)?))
            }
        };
        let seconds = get("DAF_TIMEOUT_SECS")
            .map_or(Some(120), |s| s.parse::<u64>().ok())
            .filter(|n| (1..=1800).contains(n))
            .ok_or_else(|| anyhow!("DAF_TIMEOUT_SECS must be 1 to 1800"))?;
        Ok(Self {
            transport,
            timeout: Duration::from_secs(seconds),
        })
    }

    /// A review may set a shorter attempt deadline than the transport.
    pub(crate) fn limit_timeout(&mut self, seconds: u64) {
        self.timeout = self.timeout.min(Duration::from_secs(seconds));
    }

    /// Safe for terminal and dashboard display. Never disclose paths, URLs or credentials.
    pub fn label(&self) -> String {
        match &self.transport {
            Transport::Offline => "offline",
            Transport::Exec { .. } => "exec",
            Transport::Http(http) => match http.api {
                Api::Chat => "openai",
                Api::Responses => "responses",
                Api::Anthropic => "anthropic",
                Api::Gemini => "gemini",
            },
        }
        .to_string()
    }

    /// Cache namespace excludes credential material. Use a fresh state directory
    /// after switching accounts or changing an external bridge's settings.
    pub fn identity(&self) -> String {
        let binding = match &self.transport {
            Transport::Offline => json!([self.label()]),
            Transport::Http(http) => {
                json!([self.label(), http.model, http.endpoint.as_str(), http.auth])
            }
            Transport::Exec {
                path,
                fingerprint,
                model,
            } => json!([self.label(), path, fingerprint.to_hex().as_str(), model]),
        };
        format!(
            "daf-text-v1:{}",
            blake3::hash(binding.to_string().as_bytes())
        )
    }

    pub async fn ask(&self, prompt: &str) -> Result<Answer> {
        ensure!(
            !prompt.trim().is_empty() && prompt.len() <= MAX_BYTES,
            "expected a nonempty prompt of at most 1 MiB"
        );
        tokio::time::timeout(self.timeout, async {
            match &self.transport {
                Transport::Offline => bail!("offline mode. Configure DAF_PROVIDER to ask a model"),
                Transport::Exec { path, .. } => run_bridge(path, prompt).await,
                Transport::Http(http) => http.ask(prompt).await,
            }
        })
        .await
        .map_err(|_| anyhow!("provider deadline exceeded. Remote usage is unknown"))?
    }
}

impl Http {
    fn new(api: Api, get: &impl Fn(&str) -> Option<String>) -> Result<Self> {
        let model = get("DAF_MODEL").unwrap_or_default();
        ensure!(
            !model.trim().is_empty() && model.len() <= 512 && !model.chars().any(char::is_control),
            "set DAF_MODEL to a model identifier"
        );
        let url = match get("DAF_ENDPOINT") {
            Some(url) => url,
            None => match api {
                Api::Chat => "https://api.openai.com/v1/chat/completions".to_owned(),
                Api::Responses => "https://api.openai.com/v1/responses".to_owned(),
                Api::Anthropic => "https://api.anthropic.com/v1/messages".to_owned(),
                Api::Gemini => {
                    ensure!(
                        model
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
                        "use a bare Gemini model ID"
                    );
                    format!(
                        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
                    )
                }
            },
        };
        let endpoint = Url::parse(&url).map_err(|_| anyhow!("invalid DAF_ENDPOINT"))?;
        let loopback = matches!(endpoint.host_str(), Some("127.0.0.1" | "[::1]"));
        ensure!(
            endpoint.username().is_empty()
                && endpoint.password().is_none()
                && endpoint.fragment().is_none()
                && (endpoint.scheme() == "https" || (endpoint.scheme() == "http" && loopback)),
            "use HTTPS or a literal loopback HTTP endpoint without user info or fragments"
        );
        let mut headers = HeaderMap::new();
        if api == Api::Anthropic {
            headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
        }
        let default_header = match api {
            Api::Anthropic => Some("x-api-key"),
            Api::Gemini => Some("x-goog-api-key"),
            _ => None,
        };
        let auth = get("DAF_AUTH");
        let mode = auth.as_deref().unwrap_or(if default_header.is_some() {
            "header"
        } else {
            "bearer"
        });
        let mut scheme = mode.to_owned();
        if mode != "none" {
            let key = get("DAF_API_KEY")
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    anyhow!(
                        "set DAF_API_KEY or explicitly set DAF_AUTH=none for a keyless endpoint"
                    )
                })?;
            let (name, value) = match mode {
                "bearer" => ("authorization".to_string(), format!("Bearer {key}")),
                "header" => (
                    get("DAF_AUTH_HEADER")
                        .or_else(|| default_header.map(str::to_string))
                        .ok_or_else(|| anyhow!("set DAF_AUTH_HEADER to the API key header name"))?,
                    key,
                ),
                _ => bail!("DAF_AUTH must be bearer, header or none"),
            };
            let name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| anyhow!("invalid DAF_AUTH_HEADER"))?;
            ensure!(
                !matches!(
                    name.as_str(),
                    "host"
                        | "content-length"
                        | "content-type"
                        | "connection"
                        | "transfer-encoding"
                        | "upgrade"
                        | "proxy-authorization"
                        | "anthropic-version"
                ),
                "reserved DAF_AUTH_HEADER"
            );
            let mut value = HeaderValue::from_str(&value)
                .map_err(|_| anyhow!("invalid DAF_API_KEY header value"))?;
            scheme.push_str(name.as_str());
            value.set_sensitive(true);
            headers.insert(name, value);
        }
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_proxy()
            .default_headers(headers)
            .build()
            .map_err(|_| anyhow!("could not initialize provider HTTP client"))?;
        Ok(Self {
            api,
            model,
            endpoint,
            auth: scheme,
            client,
        })
    }

    async fn ask(&self, prompt: &str) -> Result<Answer> {
        let model = &self.model;
        let body = match self.api {
            Api::Chat => json!({"model":model, "messages":[{"role":"user", "content":prompt}]}),
            Api::Responses => json!({"model":model, "input":prompt, "store":false}),
            Api::Anthropic => {
                json!({"model":model, "max_tokens":4096, "messages":[{"role":"user", "content":prompt}]})
            }
            Api::Gemini => json!({"contents":[{"role":"user", "parts":[{"text":prompt}]}]}),
        };
        let mut response = self
            .client
            .post(self.endpoint.clone())
            .json(&body)
            .send()
            .await
            .map_err(|_| anyhow!("provider connection failed"))?;
        ensure!(
            response.status().is_success(),
            "provider returned HTTP {}",
            response.status().as_u16()
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| anyhow!("provider reply interrupted"))?
        {
            ensure!(
                bytes.len() + chunk.len() <= MAX_BYTES,
                "provider reply exceeds 1 MiB"
            );
            bytes.extend_from_slice(&chunk);
        }
        self.api
            .decode(serde_json::from_slice(&bytes).map_err(|_| anyhow!("invalid provider JSON"))?)
    }
}

impl Api {
    fn decode(self, reply: Value) -> Result<Answer> {
        ensure!(reply["error"].is_null(), "provider reported an error");
        let usage = &reply["usage"];
        let (text, input, output) = match self {
            Self::Chat => {
                let choice = &reply["choices"][0];
                complete(&choice["finish_reason"], &["stop"])?;
                (
                    choice["message"]["content"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    &usage["prompt_tokens"],
                    &usage["completion_tokens"],
                )
            }
            Self::Responses => {
                complete(&reply["status"], &["completed"])?;
                let text = items(&reply["output"])
                    .filter(|item| item["type"] == "message")
                    .flat_map(|item| items(&item["content"]))
                    .filter(|part| part["type"] == "output_text")
                    .filter_map(|part| part["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                (text, &usage["input_tokens"], &usage["output_tokens"])
            }
            Self::Anthropic => {
                complete(&reply["stop_reason"], &["end_turn", "stop_sequence"])?;
                let text = items(&reply["content"])
                    .filter(|part| part["type"] == "text")
                    .filter_map(|part| part["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                (text, &usage["input_tokens"], &usage["output_tokens"])
            }
            Self::Gemini => {
                let first = &reply["candidates"][0];
                complete(&first["finishReason"], &["STOP"])?;
                let text = items(&first["content"]["parts"])
                    .filter(|part| part["thought"] != true)
                    .filter_map(|part| part["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let usage = &reply["usageMetadata"];
                (
                    text,
                    &usage["promptTokenCount"],
                    &usage["candidatesTokenCount"],
                )
            }
        };
        ensure!(!text.trim().is_empty(), "provider returned no visible text");
        Ok(Answer {
            text,
            input_tokens: input.as_u64(),
            output_tokens: output.as_u64(),
        })
    }
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn complete(status: &Value, allowed: &[&str]) -> Result<()> {
    ensure!(
        status.is_null() || status.as_str().is_some_and(|s| allowed.contains(&s)),
        "provider did not finish a complete text answer"
    );
    Ok(())
}

async fn run_bridge(path: &Path, prompt: &str) -> Result<Answer> {
    let mut child = Command::new(path)
        .env_remove("DAF_API_KEY")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| anyhow!("cannot start provider bridge"))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let mut stdout = child
        .stdout
        .take()
        .expect("piped stdout")
        .take((MAX_BYTES + 1) as u64);
    let send = async move {
        stdin
            .write_all(prompt.as_bytes())
            .await
            .map_err(|_| anyhow!("bridge input failed"))
    };
    let read = async move {
        let mut bytes = Vec::new();
        stdout
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| anyhow!("bridge output failed"))?;
        ensure!(bytes.len() <= MAX_BYTES, "bridge reply exceeds 1 MiB");
        String::from_utf8(bytes).map_err(|_| anyhow!("bridge output must be UTF-8"))
    };
    let ((), text) = tokio::try_join!(send, read)?;
    let status = child
        .wait()
        .await
        .map_err(|_| anyhow!("cannot wait for provider bridge"))?;
    ensure!(status.success(), "provider bridge failed");
    ensure!(!text.trim().is_empty(), "empty provider bridge reply");
    Ok(Answer {
        text,
        input_tokens: None,
        output_tokens: None,
    })
}

#[cfg(test)]
mod tests;
