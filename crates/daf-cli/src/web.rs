//! Local dashboard. The random URL fragment never appears in HTTP request paths.
use crate::session::Session;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tokio::{net::TcpListener, sync::Mutex};
use uuid::Uuid;

#[derive(Clone)]
struct Local {
    host: String,
    key: String,
    session: Arc<Mutex<Session>>,
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error":message}))).into_response()
}

async fn guard(State(ctx): State<Local>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    if headers.get(header::HOST).and_then(|h| h.to_str().ok()) != Some(&ctx.host)
        || headers
            .get(header::ORIGIN)
            .is_some_and(|v| v != &format!("http://{}", ctx.host))
    {
        return error(StatusCode::FORBIDDEN, "Open the original local address.");
    }
    // Restrict all paths except the three public static assets.
    if !matches!(request.uri().path(), "/" | "/app.js" | "/style.css")
        && headers.get("x-daf").and_then(|h| h.to_str().ok()) != Some(&ctx.key)
    {
        return error(
            StatusCode::UNAUTHORIZED,
            "Open the private link printed by daf web.",
        );
    }
    let mut response = next.run(request).await;
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
        ),
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

async fn current(State(ctx): State<Local>) -> Response {
    match ctx.session.try_lock() {
        Ok(s) => Json(s.view()).into_response(),
        Err(_) => error(
            StatusCode::CONFLICT,
            "A request is running. Try again after it finishes.",
        ),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    input: String,
}

async fn send(State(ctx): State<Local>, Json(body): Json<Message>) -> Response {
    let Ok(mut session) = ctx.session.try_lock_owned() else {
        return error(
            StatusCode::CONFLICT,
            "A request is running. No second request was sent.",
        );
    };
    // Finish accounting after a browser disconnect, even for a partially billed response.
    tokio::spawn(async move {
        match session.submit(&body.input).await {
            Ok(reply) => Json(json!({"reply":reply,"session":session.view()})).into_response(),
            Err(e) => error(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string()),
        }
    })
    .await
    .unwrap_or_else(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Session interrupted. Check the terminal.",
        )
    })
}

fn routes(local: Local) -> Router {
    Router::new()
        .route("/", get(|| async { Html(include_str!("web/index.html")) }))
        .route(
            "/style.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("web/style.css"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("web/app.js"),
                )
            }),
        )
        .route("/api/session", get(current))
        .route("/api/submit", post(send))
        .layer(DefaultBodyLimit::max(100 * 1024))
        .layer(middleware::from_fn_with_state(local.clone(), guard))
        .with_state(local)
}

pub async fn serve(session: Session, port: u16) -> anyhow::Result<()> {
    let socket = TcpListener::bind(("127.0.0.1", port)).await?;
    let local = Local {
        host: socket.local_addr()?.to_string(),
        key: Uuid::new_v4().to_string(),
        session: Arc::new(Mutex::new(session)),
    };
    eprintln!(
        "DAF · Open this private link locally. Ctrl+C stops the dashboard.\nhttp://{}/#{}",
        local.host, local.key
    );
    axum::serve(socket, routes(local))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
