//! In-process A2A mock agents on `127.0.0.1:0`, one per protocol version. Test support only.

// Each test binary uses a subset of these helpers; test code may unwrap and index.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing
)]

use std::sync::{Arc, Mutex, MutexGuard};

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

/// Which wire version the mock speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    V1,
    V03,
}

/// Forced misbehaviour for the next send.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// JSON-RPC error with this code and message.
    Rpc(i64, String),
    /// Plain HTTP status on the send endpoint.
    Status(u16),
    /// HTTP 200 with `text/html`.
    Html,
    /// HTTP 200 JSON body of about 9 MiB.
    Oversized,
    /// Never answers.
    Hang,
    /// Response whose `id` does not match the request.
    MismatchedId,
    /// HTTP 200 with `application/json` but a body that is not JSON.
    BadJson,
    /// Non-2xx status carrying a JSON-RPC error envelope: (status, code, message).
    RpcStatus(u16, i64, String),
}

/// Mutable behaviour script shared between the test and the handlers.
#[derive(Debug, Default)]
pub struct Script {
    /// Card requests answered with 503 before the first 200.
    pub card_failures: u32,
    /// Replaces the card body (and content type) entirely.
    pub card_override: Option<(String, String)>,
    /// Each card request waits this long before answering.
    pub card_delay: Option<std::time::Duration>,
    /// Non-terminal `working` polls before the final state.
    pub working_polls: u32,
    /// Logical final state: `completed`, `failed`, `canceled`, `rejected`, `input-required`,
    /// `auth-required`, or `unspecified`. Mapped to the wire name for the flavor.
    pub final_state: Option<String>,
    /// Artifacts for a completed task. Defaults to one JSON object artifact.
    pub artifacts: Option<Value>,
    /// Status message text for the final task.
    pub status_text: Option<String>,
    /// Send answers with this Message (text or data parts) instead of a task.
    pub send_message: Option<Value>,
    /// Forced fault on the send.
    pub send_fault: Option<Fault>,
    /// Everything the mock received, in order.
    pub requests: Vec<Logged>,
    polls_done: u32,
}

/// One received JSON-RPC request, as the tests inspect it.
#[derive(Debug, Clone, PartialEq)]
pub struct Logged {
    pub method: String,
    pub id: Value,
    /// Payload of the first data part of `params.message`, for sends.
    pub data: Option<Value>,
    /// The `A2A-Version` header, when present.
    pub a2a_version: Option<String>,
}

#[derive(Clone)]
struct AppState {
    flavor: Flavor,
    base: String,
    script: Arc<Mutex<Script>>,
}

/// A running mock agent. The server stops when the test runtime shuts down.
pub struct MockAgent {
    pub base: String,
    script: Arc<Mutex<Script>>,
}

impl MockAgent {
    /// Starts a mock of `flavor` on an ephemeral loopback port.
    pub async fn start(flavor: Flavor) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let script = Arc::new(Mutex::new(Script::default()));
        let state = AppState {
            flavor,
            base: base.clone(),
            script: Arc::clone(&script),
        };
        let app = Router::new()
            .route("/.well-known/agent-card.json", get(card))
            .route("/", post(rpc))
            .with_state(state);
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self { base, script }
    }

    /// The agent base URL with a trailing slash, as passed to `--agent`.
    pub fn url(&self) -> reqwest::Url {
        reqwest::Url::parse(&self.base).unwrap()
    }

    /// Locks the script for the test to set up or inspect.
    pub fn script(&self) -> MutexGuard<'_, Script> {
        self.script.lock().unwrap()
    }

    /// Requests received so far.
    pub fn requests(&self) -> Vec<Logged> {
        self.script().requests.clone()
    }
}

fn wire_state(flavor: Flavor, logical: &str) -> String {
    match (flavor, logical) {
        (Flavor::V1, "unspecified") => "TASK_STATE_UNSPECIFIED".into(),
        (Flavor::V1, other) => format!("TASK_STATE_{}", other.to_uppercase().replace('-', "_")),
        (Flavor::V03, "unspecified") => "unknown".into(),
        (Flavor::V03, other) => other.to_string(),
    }
}

fn default_artifacts(flavor: Flavor) -> Value {
    let part = match flavor {
        Flavor::V1 => json!({"data": {"answer": 1}, "mediaType": "application/json"}),
        Flavor::V03 => json!({"kind": "data", "data": {"answer": 1}}),
    };
    json!([{"artifactId": "a1", "parts": [part]}])
}

fn card_body(flavor: Flavor, base: &str) -> Value {
    match flavor {
        Flavor::V1 => json!({
            "name": "mock", "description": "mock", "version": "0.1.0",
            "capabilities": {}, "defaultInputModes": ["application/json"],
            "defaultOutputModes": ["application/json"], "skills": [],
            "supportedInterfaces": [{"url": base, "protocolBinding": "JSONRPC", "protocolVersion": "1.0"}]
        }),
        Flavor::V03 => json!({
            "name": "mock", "description": "mock", "version": "0.1.0",
            "capabilities": {}, "defaultInputModes": ["application/json"],
            "defaultOutputModes": ["application/json"], "skills": [],
            "protocolVersion": "0.3.0", "url": base, "preferredTransport": "JSONRPC"
        }),
    }
}

async fn card(State(state): State<AppState>) -> Response {
    let delay = state.script.lock().unwrap().card_delay;
    if let Some(delay) = delay {
        tokio::time::sleep(delay).await;
    }
    let mut script = state.script.lock().unwrap();
    if script.card_failures > 0 {
        script.card_failures -= 1;
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    if let Some((content_type, body)) = script.card_override.clone() {
        return ([(header::CONTENT_TYPE, content_type)], body).into_response();
    }
    let body = card_body(state.flavor, &state.base);
    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

fn task_json(flavor: Flavor, id: &str, state: &str, script: &Script) -> Value {
    let wire = wire_state(flavor, state);
    let mut status = json!({"state": wire});
    if let Some(text) = &script.status_text {
        status["message"] = json!({"role": "agent", "parts": [{"text": text}]});
    }
    let artifacts = if state == "completed" {
        script
            .artifacts
            .clone()
            .unwrap_or_else(|| default_artifacts(flavor))
    } else {
        json!([])
    };
    let mut task = json!({"id": id, "contextId": "c1", "status": status, "artifacts": artifacts});
    if flavor == Flavor::V03 {
        task["kind"] = json!("task");
    }
    task
}

async fn rpc(State(state): State<AppState>, headers: HeaderMap, body: String) -> Response {
    let request: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let method = request["method"].as_str().unwrap_or_default().to_string();
    let id = request["id"].clone();
    let data = request["params"]["message"]["parts"][0]["data"].clone();
    let a2a_version = headers
        .get("A2A-Version")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let early: Result<Option<Fault>, Response> = {
        let mut script = state.script.lock().unwrap();
        script.requests.push(Logged {
            method: method.clone(),
            id: id.clone(),
            data: (!data.is_null()).then_some(data),
            a2a_version,
        });
        if method == state.flavor.send_method_name() {
            Ok(script.send_fault.take())
        } else if method == state.flavor.get_method_name() {
            let final_state = script
                .final_state
                .clone()
                .unwrap_or_else(|| "completed".into());
            let task = if script.polls_done < script.working_polls {
                script.polls_done += 1;
                task_json(state.flavor, "t1", "working", &script)
            } else {
                task_json(state.flavor, "t1", &final_state, &script)
            };
            Err(reply(&id, task))
        } else {
            Err(reply_error(&id, -32601, "method not found"))
        }
    };
    match early {
        Ok(fault) => send_response(&state, &id, fault).await,
        Err(response) => response,
    }
}

async fn send_response(state: &AppState, id: &Value, fault: Option<Fault>) -> Response {
    match fault {
        Some(Fault::Rpc(code, message)) => reply_error(id, code, &message),
        Some(Fault::Status(status)) => StatusCode::from_u16(status)
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
            .into_response(),
        Some(Fault::Html) => {
            ([(header::CONTENT_TYPE, "text/html")], "<html>oops</html>").into_response()
        }
        Some(Fault::Oversized) => {
            let filler = "x".repeat(9 * 1024 * 1024);
            let body = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":\"{filler}\"}}");
            ([(header::CONTENT_TYPE, "application/json")], body).into_response()
        }
        Some(Fault::Hang) => {
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            StatusCode::OK.into_response()
        }
        Some(Fault::MismatchedId) => reply(&json!(9999), json!({"id": "t1"})),
        Some(Fault::BadJson) => {
            ([(header::CONTENT_TYPE, "application/json")], "not json").into_response()
        }
        Some(Fault::RpcStatus(status, code, message)) => {
            let body =
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
            (
                StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                [(header::CONTENT_TYPE, "application/json")],
                body.to_string(),
            )
                .into_response()
        }
        None => {
            let script = state.script.lock().unwrap();
            let result = match &script.send_message {
                Some(message) => match state.flavor {
                    Flavor::V1 => json!({"message": message}),
                    Flavor::V03 => {
                        let mut m = message.clone();
                        m["kind"] = json!("message");
                        m
                    }
                },
                None => {
                    let initial = if script.working_polls > 0 {
                        "working"
                    } else {
                        "completed"
                    };
                    let final_state = script
                        .final_state
                        .clone()
                        .unwrap_or_else(|| "completed".into());
                    let state_name = if script.working_polls > 0 {
                        initial
                    } else {
                        final_state.as_str()
                    };
                    let task = task_json(state.flavor, "t1", state_name, &script);
                    match state.flavor {
                        Flavor::V1 => json!({"task": task}),
                        Flavor::V03 => task,
                    }
                }
            };
            drop(script);
            reply(id, result)
        }
    }
}

fn reply(id: &Value, result: Value) -> Response {
    let body = json!({"jsonrpc": "2.0", "id": id, "result": result});
    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

fn reply_error(id: &Value, code: i64, message: &str) -> Response {
    let body = json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
    (
        [(header::CONTENT_TYPE, "application/json")],
        Body::from(body.to_string()),
    )
        .into_response()
}

impl Flavor {
    fn send_method_name(self) -> &'static str {
        match self {
            Flavor::V1 => "SendMessage",
            Flavor::V03 => "message/send",
        }
    }

    fn get_method_name(self) -> &'static str {
        match self {
            Flavor::V1 => "GetTask",
            Flavor::V03 => "tasks/get",
        }
    }
}
