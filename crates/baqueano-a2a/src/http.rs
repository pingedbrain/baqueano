//! HTTP layer: client construction, bounded reads, content-type check, card polling, JSON-RPC posts.

use std::time::{Duration, Instant};

use reqwest::header::{CONTENT_TYPE, HeaderValue};
use reqwest::{Client, Response, StatusCode, Url};
use serde_json::{Value, json};

use crate::wire::{Version, check_envelope};
use crate::{Error, MAX_TIMEOUT_SECS, excerpt, redact};

/// Largest response body read into memory (8 MiB).
pub const MAX_BODY: usize = 8 * 1024 * 1024;

/// The overall run budget: one deadline shared by every request, plus the seconds for messages.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    /// Instant after which nothing else starts.
    pub deadline: Instant,
    /// The configured timeout in seconds, for messages.
    pub secs: u64,
}

impl Budget {
    /// Time left before the deadline, or `None` once it has passed.
    pub fn left(&self) -> Option<Duration> {
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
    }

    /// A budget of `secs` seconds starting now.
    pub fn from_secs(secs: u64) -> Self {
        // Clamped to the maximum accepted timeout so the deadline arithmetic cannot overflow.
        Self {
            deadline: Instant::now() + Duration::from_secs(secs.min(MAX_TIMEOUT_SECS)),
            secs,
        }
    }

    fn timed_out(&self) -> Error {
        Error::Timeout(self.secs)
    }
}

/// Delay before retry `attempt` (0-based): 100 ms, doubling, capped at 2 s.
pub fn backoff(attempt: u32) -> Duration {
    let ms = 100u64.saturating_mul(1u64 << attempt.min(20));
    Duration::from_millis(ms.min(2000))
}

/// Builds the HTTP client. Uses the builder so a TLS or setup failure is an error, not a panic.
pub fn client() -> Result<Client, Error> {
    Client::builder()
        .build()
        .map_err(|e| Error::Transport(e.without_url()))
}

/// Accepts `application/json` (parameters ignored) and `+json` subtypes; rejects everything else.
pub fn check_json_content_type(value: Option<&str>) -> Result<(), Error> {
    let media = value
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if media == "application/json" || media.ends_with("+json") {
        Ok(())
    } else {
        Err(Error::ContentType(excerpt(value.unwrap_or("(none)"))))
    }
}

fn push_bounded(buffer: &mut Vec<u8>, chunk: &[u8]) -> Result<(), Error> {
    if buffer.len().saturating_add(chunk.len()) > MAX_BODY {
        return Err(Error::TooLarge);
    }
    buffer.extend_from_slice(chunk);
    Ok(())
}

/// Concatenates chunks, stopping at the first chunk that would exceed `MAX_BODY`.
#[cfg(test)]
pub fn collect_bounded<I: IntoIterator<Item = Vec<u8>>>(chunks: I) -> Result<Vec<u8>, Error> {
    let mut buffer = Vec::new();
    for chunk in chunks {
        push_bounded(&mut buffer, &chunk)?;
    }
    Ok(buffer)
}

/// Reads a response body chunk by chunk, never holding more than `MAX_BODY` bytes.
pub async fn read_bounded(mut response: Response) -> Result<Vec<u8>, Error> {
    let mut buffer = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| Error::Transport(e.without_url()))?
    {
        push_bounded(&mut buffer, &chunk)?;
    }
    Ok(buffer)
}

fn content_type(response: &Response) -> Option<String> {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

/// Fetches and parses the agent card. Non-200 responses and connection errors are retried until
/// the budget runs out; a 200 with a bad body fails at once.
pub async fn fetch_card(
    client: &Client,
    card_url: &Url,
    budget: Budget,
) -> Result<crate::card::Card, Error> {
    let shown = redact(card_url);
    let mut attempt = 0u32;
    let mut last = String::from("no response");
    loop {
        let Some(left) = budget.left() else {
            return Err(Error::Card {
                url: shown,
                reason: format!("timed out waiting for HTTP 200 (last: {last})"),
            });
        };
        match client.get(card_url.clone()).timeout(left).send().await {
            Ok(response) if response.status() == StatusCode::OK => {
                check_json_content_type(content_type(&response).as_deref())?;
                let body = read_bounded(response).await?;
                return serde_json::from_slice(&body).map_err(|_| Error::Card {
                    url: shown,
                    reason: "response is not a valid agent card".into(),
                });
            }
            Ok(response) => last = format!("HTTP {}", response.status().as_u16()),
            Err(e) if e.is_timeout() => last = "request timed out".into(),
            Err(_) => last = "connection failed".into(),
        }
        if let Some(left) = budget.left() {
            tokio::time::sleep(backoff(attempt).min(left)).await;
        }
        attempt = attempt.saturating_add(1);
    }
}

/// One JSON-RPC call. Returns the envelope's `result`. v1.0 requests carry `A2A-Version: 1.0`.
pub async fn rpc(
    client: &Client,
    url: &Url,
    version: Version,
    method: &str,
    id: u64,
    params: Value,
    budget: Budget,
) -> Result<Value, Error> {
    let left = budget.left().ok_or_else(|| budget.timed_out())?;
    let body = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    }))
    .map_err(|e| Error::Protocol(format!("cannot encode request: {e}")))?;
    let mut request = client
        .post(url.clone())
        .header(CONTENT_TYPE, "application/json")
        .timeout(left)
        .body(body);
    if version == Version::V1 {
        request = request.header("A2A-Version", HeaderValue::from_static("1.0"));
    }
    let response = request.send().await.map_err(|e| {
        if e.is_timeout() {
            budget.timed_out()
        } else {
            Error::Transport(e.without_url())
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        let http = Error::Http {
            url: redact(url),
            status: status.as_u16(),
        };
        // An error status may still carry a JSON-RPC error envelope; surface that when it does.
        let Ok(bytes) = read_bounded(response).await else {
            return Err(http);
        };
        let envelope = serde_json::from_slice::<Value>(&bytes).ok();
        if let Some(Err(e @ (Error::Rpc { .. } | Error::VersionNotSupported))) =
            envelope.as_ref().map(|e| check_envelope(e, id))
        {
            return Err(e);
        }
        return Err(http);
    }
    check_json_content_type(content_type(&response).as_deref())?;
    let bytes = read_bounded(response).await?;
    let envelope: Value = serde_json::from_slice(&bytes)
        .map_err(|_| Error::Protocol("response is not valid JSON".into()))?;
    check_envelope(&envelope, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::time::Duration;

    #[test]
    fn html_content_type_is_rejected_and_json_accepted() {
        assert!(matches!(
            check_json_content_type(Some("text/html")),
            Err(Error::ContentType(_))
        ));
        assert!(matches!(
            check_json_content_type(None),
            Err(Error::ContentType(_))
        ));
        assert!(check_json_content_type(Some("application/json")).is_ok());
        assert!(check_json_content_type(Some("application/json; charset=utf-8")).is_ok());
    }

    #[test]
    fn backoff_doubles_from_100ms_and_caps_at_2s() {
        let seq: Vec<Duration> = (0..7).map(backoff).collect();
        assert_eq!(
            seq,
            [100, 200, 400, 800, 1600, 2000, 2000]
                .map(Duration::from_millis)
                .to_vec()
        );
    }

    #[test]
    fn body_at_limit_is_kept() {
        let chunk = vec![0u8; 1 << 20];
        let body = collect_bounded((0..8).map(|_| chunk.clone())).expect("8 MiB is allowed");
        assert_eq!(body.len(), MAX_BODY);
    }

    #[test]
    fn oversized_body_stops_after_limit_plus_one_chunk() {
        let pulled = Cell::new(0usize);
        let chunks = std::iter::from_fn(|| {
            pulled.set(pulled.get() + 1);
            (pulled.get() <= 100).then(|| vec![0u8; 1 << 20])
        });
        assert!(matches!(collect_bounded(chunks), Err(Error::TooLarge)));
        assert!(pulled.get() <= 9, "pulled {} chunks", pulled.get());
    }
}
