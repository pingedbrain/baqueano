//! `baqueano-a2a`: a minimal A2A client that sends one JSON object to an agent and returns the
//! first JSON artifact of the result. Negotiates protocol v1.0 or v0.3 (JSON-RPC) from the card.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

mod card;
mod http;
mod wire;

use wire::{SendReply, TaskState, Version};

/// Every way a run can fail. Display text never carries headers, bodies, or URL credentials.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The overall deadline passed.
    #[error("timed out after {0}s")]
    Timeout(u64),
    /// The agent card could not be fetched or is not a card.
    #[error("agent card at {url}: {reason}")]
    Card {
        /// Card URL without credentials.
        url: String,
        /// What went wrong.
        reason: String,
    },
    /// No JSON-RPC v1.0 or v0.3 interface; the offered pairs are listed.
    #[error("no supported JSON-RPC interface in the agent card (offered: {0})")]
    NoInterface(String),
    /// A non-success HTTP status.
    #[error("HTTP {status} from {url}")]
    Http {
        /// Endpoint URL without credentials.
        url: String,
        /// HTTP status code.
        status: u16,
    },
    /// A connection or transport failure (URL removed).
    #[error("request failed: {0}")]
    Transport(reqwest::Error),
    /// A response whose content type is not JSON.
    #[error("unexpected content type '{0}' (expected application/json)")]
    ContentType(String),
    /// A response body above the 8 MiB limit.
    #[error("response body exceeds the 8 MiB limit")]
    TooLarge,
    /// The peer broke the protocol (bad envelope, state, or shape).
    #[error("protocol error: {0}")]
    Protocol(String),
    /// A JSON-RPC error object from the agent.
    #[error("JSON-RPC error {code}: {message}")]
    Rpc {
        /// JSON-RPC error code.
        code: i64,
        /// Error message, bounded.
        message: String,
    },
    /// The agent answered with JSON-RPC code -32009.
    #[error("agent does not support the requested protocol version")]
    VersionNotSupported,
    /// The task ended in a state other than completed.
    #[error("task ended in state {state}: {text}")]
    Task {
        /// Wire state name.
        state: String,
        /// Status text from the agent, bounded.
        text: String,
    },
    /// The result had no JSON-object data part.
    #[error("no JSON artifact ({0})")]
    NoArtifact(&'static str),
    /// The output file could not be written.
    #[error("cannot write {}: {source}", .path.display())]
    Output {
        /// Output path as given.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

pub use http::Budget;

/// Largest accepted `--timeout`, in seconds (one day).
pub const MAX_TIMEOUT_SECS: u64 = 86_400;

/// Sends `input` to the agent at `agent` and returns the first JSON object artifact (or the data
/// object of a message reply). Each request and poll is bounded by `budget`'s shared deadline.
pub async fn send(
    agent: &reqwest::Url,
    input: serde_json::Map<String, Value>,
    budget: Budget,
) -> Result<serde_json::Map<String, Value>, Error> {
    let client = http::client()?;
    let base = agent_base(agent);
    let card_url = card_url(agent)?;
    let card = http::fetch_card(&client, &card_url, budget).await?;
    let endpoint = card::negotiate(&card, &base)?;
    let version = endpoint.version;
    let params = send_params(version, &message_id(), input);
    let result = http::rpc(
        &client,
        &endpoint.url,
        version,
        version.send_method(),
        1,
        params,
        budget,
    )
    .await?;
    let mut task = match wire::parse_send_reply(version, result)? {
        SendReply::Message(message) => return wire::output_from_parts(version, &message.parts),
        SendReply::Task(task) => task,
    };
    let mut id = 2u64;
    let mut attempt = 0u32;
    loop {
        match version.state(&task.status.state)? {
            TaskState::Completed => return wire::task_output(version, &task),
            state if state.is_pollable() => {}
            _ => {
                let text = task
                    .status
                    .message
                    .as_ref()
                    .map(wire::Message::text)
                    .unwrap_or_default();
                let text = if text.is_empty() {
                    "no status text".to_owned()
                } else {
                    excerpt(&text)
                };
                let state = excerpt(&task.status.state);
                return Err(Error::Task { state, text });
            }
        }
        let left = budget.left().ok_or(Error::Timeout(budget.secs))?;
        tokio::time::sleep(http::backoff(attempt).min(left)).await;
        attempt = attempt.saturating_add(1);
        let result = http::rpc(
            &client,
            &endpoint.url,
            version,
            version.get_method(),
            id,
            json!({"id": task.id}),
            budget,
        )
        .await?;
        task = wire::parse_task(version, result)?;
        id = id.saturating_add(1);
    }
}

/// The agent URL with its path normalised to a trailing slash. Relative interface URLs resolve
/// against this base.
fn agent_base(agent: &reqwest::Url) -> reqwest::Url {
    let mut base = agent.clone();
    if !base.path().ends_with('/') {
        let path = format!("{}/", base.path());
        base.set_path(&path);
    }
    base
}

/// `{agent}/.well-known/agent-card.json`.
fn card_url(agent: &reqwest::Url) -> Result<reqwest::Url, Error> {
    agent_base(agent)
        .join(".well-known/agent-card.json")
        .map_err(|_| Error::Protocol("invalid agent URL".into()))
}

fn send_params(version: Version, message_id: &str, input: serde_json::Map<String, Value>) -> Value {
    match version {
        Version::V1 => json!({"message": {
            "messageId": message_id,
            "role": "ROLE_USER",
            "parts": [{"data": input, "mediaType": "application/json"}],
        }}),
        Version::V03 => json!({
            "message": {
                "kind": "message",
                "messageId": message_id,
                "role": "user",
                "parts": [{"kind": "data", "data": input}],
            },
            "configuration": {"blocking": true},
        }),
    }
}

/// Unique enough for one run: process id plus a nanosecond clock reading.
fn message_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("baqueano-a2a-{}-{nanos}", std::process::id())
}

/// Writes `object` plus a newline to `path` atomically: a temporary file in the same directory is
/// flushed and renamed over `path`. On any failure no file is left behind and `path` is untouched.
pub fn write_output(path: &Path, object: &serde_json::Map<String, Value>) -> Result<(), Error> {
    let fail = |source: std::io::Error| Error::Output {
        path: path.to_owned(),
        source,
    };
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut bytes = serde_json::to_vec(object)
        .map_err(|e| Error::Protocol(format!("cannot encode output: {e}")))?;
    bytes.push(b'\n');
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(fail)?;
    file.write_all(&bytes).map_err(fail)?;
    // The temporary file is created 0600; outputs are ordinary world-readable files.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o644))
            .map_err(fail)?;
    }
    file.as_file().sync_all().map_err(fail)?;
    file.persist(path).map_err(|e| fail(e.error))?;
    Ok(())
}

/// Maximum characters of a response or status text shown to the user.
const EXCERPT_CHARS: usize = 200;

/// Cuts text to a bounded excerpt for messages.
pub fn excerpt(text: &str) -> String {
    text.chars().take(EXCERPT_CHARS).collect()
}

/// The agent URL without userinfo or query, for messages.
pub fn redact(url: &reqwest::Url) -> String {
    let mut url = url.clone();
    // Clearing credentials on a URL with a host cannot fail; the results are ignored.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_drops_userinfo_and_query() {
        let url = reqwest::Url::parse("http://user:secret@127.0.0.1:1/a?token=x").expect("url");
        assert_eq!(redact(&url), "http://127.0.0.1:1/a");
        let plain = reqwest::Url::parse("http://127.0.0.1:1").expect("url");
        assert_eq!(redact(&plain), "http://127.0.0.1:1/");
    }

    #[test]
    fn card_url_and_interface_base_follow_the_agent_path() {
        let agent = reqwest::Url::parse("http://h/agent").expect("url");
        assert_eq!(agent_base(&agent).as_str(), "http://h/agent/");
        assert_eq!(
            card_url(&agent).expect("url").as_str(),
            "http://h/agent/.well-known/agent-card.json"
        );
    }

    #[test]
    fn excerpt_cuts_to_200_chars() {
        assert_eq!(excerpt("short"), "short");
        assert_eq!(excerpt(&"a".repeat(300)).chars().count(), 200);
        assert_eq!(excerpt(&"é".repeat(250)).chars().count(), 200);
    }
}
