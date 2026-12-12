use super::*;
use axum::{Router, extract::Json, http::StatusCode, routing::post};
use tokio::net::TcpListener;

fn configured(pairs: &[(&str, &str)]) -> Result<Provider> {
    Provider::configure(|name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.to_string())
    })
}

#[tokio::test]
async fn default_is_offline_and_invalid_configuration_fails_closed() {
    let p = configured(&[]).unwrap();
    assert_eq!(p.label(), "offline");
    assert!(p.ask("hello").await.is_err());
    for endpoint in [
        "http://example.com",
        "https://demo@example.com",
        "https://example.com/#frag",
        "file:///tmp/x",
    ] {
        assert!(
            configured(&[
                ("DAF_PROVIDER", "openai"),
                ("DAF_MODEL", "test"),
                ("DAF_ENDPOINT", endpoint),
                ("DAF_AUTH", "none")
            ])
            .is_err()
        );
    }
    for pairs in [
        vec![("DAF_PROVIDER", "unknown")],
        vec![("DAF_PROVIDER", "responses"), ("DAF_MODEL", "test")],
        vec![
            ("DAF_PROVIDER", "anthropic"),
            ("DAF_MODEL", "test"),
            ("DAF_API_KEY", "a\r\nb"),
        ],
        vec![
            ("DAF_PROVIDER", "gemini"),
            ("DAF_MODEL", "../x"),
            ("DAF_AUTH", "none"),
        ],
        vec![("DAF_PROVIDER", "exec"), ("DAF_EXEC", "relative")],
        vec![("DAF_TIMEOUT_SECS", "0")],
    ] {
        assert!(configured(&pairs).is_err());
    }
}

async fn call(
    name: &str,
    extra: &[(&str, &str)],
    status: StatusCode,
    reply: String,
) -> (Result<Answer>, HeaderMap, Value) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/endpoint", listener.local_addr().unwrap());
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    let app = Router::new().route(
        "/endpoint",
        post(
            move |headers: HeaderMap, Json(body): Json<Value>| async move {
                tx.try_send((headers, body)).unwrap();
                (status, [("location", "/redirect")], reply)
            },
        ),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut vars = vec![
        ("DAF_ENDPOINT", url.as_str()),
        ("DAF_PROVIDER", name),
        ("DAF_MODEL", "local-test"),
        ("DAF_API_KEY", "fixture"),
    ];
    vars.extend_from_slice(extra);
    let p = configured(&vars).unwrap();
    assert_eq!(p.label(), name);
    let result = p.ask("example").await;
    server.abort();
    let (headers, body) = rx.try_recv().expect("expected a loopback request");
    (result, headers, body)
}

#[tokio::test]
async fn sends_native_requests_and_extracts_only_visible_text_and_reported_usage() {
    let cases = [
        (
            "openai",
            "authorization",
            "Bearer fixture",
            json!({"model":"local-test","messages":[{"role":"user","content":"example"}]}),
            json!({"choices":[{"finish_reason":"stop","message":{"content":"ok"}}],"usage":{"prompt_tokens":7,"completion_tokens":2}}),
        ),
        (
            "responses",
            "authorization",
            "Bearer fixture",
            json!({"model":"local-test","input":"example","store":false}),
            json!({"status":"completed","output":[{"type":"reasoning"},{"type":"message","content":[{"type":"output_text","text":"ok"}]}],"usage":{"input_tokens":7,"output_tokens":2}}),
        ),
        (
            "anthropic",
            "x-api-key",
            "fixture",
            json!({"model":"local-test","max_tokens":4096,"messages":[{"role":"user","content":"example"}]}),
            json!({"stop_reason":"end_turn","content":[{"type":"thinking","text":"internal"},{"type":"text","text":"ok"}],"usage":{"input_tokens":7,"output_tokens":2}}),
        ),
        (
            "gemini",
            "x-goog-api-key",
            "fixture",
            json!({"contents":[{"role":"user","parts":[{"text":"example"}]}]}),
            json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"thought":true,"text":"internal"},{"text":"ok"}]}}],"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":2}}),
        ),
    ];
    for (name, header, value, expected, reply) in cases {
        let (result, headers, body) = call(name, &[], StatusCode::OK, reply.to_string()).await;
        let answer = result.unwrap();
        assert_eq!(headers[header], value);
        if name == "anthropic" {
            assert_eq!(headers["anthropic-version"], "2023-06-01");
        }
        assert_eq!(body, expected);
        assert_eq!(answer.text, "ok");
        assert_eq!(
            (answer.input_tokens, answer.output_tokens),
            (Some(7), Some(2))
        );
    }
}

#[tokio::test]
async fn supports_custom_headers_and_keyless_local_models() {
    let reply = json!({"choices":[{"message":{"content":"ok"}}]}).to_string();
    let (result, headers, _) = call(
        "openai",
        &[("DAF_AUTH", "header"), ("DAF_AUTH_HEADER", "api-key")],
        StatusCode::OK,
        reply.clone(),
    )
    .await;
    let answer = result.unwrap();
    assert_eq!((answer.input_tokens, answer.output_tokens), (None, None));
    assert_eq!(headers["api-key"], "fixture");
    assert!(!headers.contains_key("authorization"));
    let (result, headers, _) = call("openai", &[("DAF_AUTH", "none")], StatusCode::OK, reply).await;
    result.unwrap();
    assert!(!headers.contains_key("authorization"));
    assert!(!headers.values().any(|v| v == "fixture"));
}

#[tokio::test]
async fn rejects_redirects_errors_truncation_and_large_bodies_without_echoing() {
    for (status, body, expected) in [
        (StatusCode::TEMPORARY_REDIRECT, "private".into(), "307"),
        (StatusCode::UNAUTHORIZED, "private".into(), "401"),
        (StatusCode::OK, "private".into(), "invalid provider JSON"),
        (
            StatusCode::OK,
            json!({"choices":[{"finish_reason":"length","message":{"content":"private"}}]})
                .to_string(),
            "complete text",
        ),
        (StatusCode::OK, "x".repeat(MAX_BYTES + 1), "1 MiB"),
    ] {
        let (result, _, _) = call("openai", &[], status, body).await;
        let message = result.unwrap_err().to_string();
        assert!(message.contains(expected), "{message}");
        assert!(!message.contains("private") && !message.contains("fixture"));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn bridge_uses_stdin_without_shell_interpolation_and_obeys_deadline() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("local bridge");
    let bridge = |code: &str| {
        std::fs::write(&path, format!("#!/bin/sh\n{code}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        configured(&[
            ("DAF_PROVIDER", "exec"),
            ("DAF_EXEC", path.to_str().unwrap()),
        ])
        .unwrap()
    };
    let prompt = "example ; $(printf bad) * \n🌀";
    let answer = bridge("test $# = 0 && exec /bin/cat")
        .ask(prompt)
        .await
        .unwrap();
    assert_eq!(answer.text, prompt);
    assert!(answer.input_tokens.is_none());
    let err = bridge("echo private >&2; exit 2")
        .ask(prompt)
        .await
        .unwrap_err();
    assert!(!err.to_string().contains("private"));
    let mut slow = bridge("exec /bin/sleep 3");
    slow.timeout = Duration::from_millis(100);
    assert!(
        slow.ask(prompt)
            .await
            .unwrap_err()
            .to_string()
            .contains("deadline")
    );
}

#[test]
fn cache_identity_binds_configuration_and_excludes_credentials() {
    let identity = |model: &str, endpoint: &str, auth: &str, key: &str| {
        configured(&[
            ("DAF_PROVIDER", "openai"),
            ("DAF_MODEL", model),
            ("DAF_ENDPOINT", endpoint),
            ("DAF_AUTH", auth),
            ("DAF_API_KEY", key),
        ])
        .unwrap()
        .identity()
    };
    let endpoint = "https://example.org/api";
    let id = identity("a", endpoint, "bearer", "first");
    assert_eq!(id, identity("a", endpoint, "bearer", "second"));
    assert_ne!(id, identity("b", endpoint, "bearer", "first"));
    assert_ne!(
        id,
        identity("a", "https://example.org/api2", "bearer", "first")
    );
    assert_ne!(id, identity("a", endpoint, "none", "first"));
    assert!(!id.contains("example.org") && !id.contains("first"));
}
