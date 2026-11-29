//! Library tests against in-process mock agents on `127.0.0.1:0`. No network, no API keys.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use baqueano_a2a::{Budget, Error, send, write_output};
use common::{Fault, Flavor, MockAgent};
use serde_json::{Map, Value, json};

fn input() -> Map<String, Value> {
    json!({"query": "x"}).as_object().cloned().unwrap()
}

fn answer() -> Map<String, Value> {
    json!({"answer": 1}).as_object().cloned().unwrap()
}

fn count(agent: &MockAgent, method: &str) -> usize {
    agent
        .requests()
        .iter()
        .filter(|r| r.method == method)
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn round_trip_v1() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().working_polls = 1;
    let out = send(&agent.url(), input(), Budget::from_secs(10))
        .await
        .unwrap();
    assert_eq!(out, answer());
    assert_eq!(count(&agent, "SendMessage"), 1, "exactly one send");
    let sent = agent
        .requests()
        .into_iter()
        .find(|r| r.method == "SendMessage")
        .unwrap();
    assert_eq!(sent.data, Some(json!({"query": "x"})));
    assert_eq!(sent.a2a_version.as_deref(), Some("1.0"));
    assert!(
        count(&agent, "GetTask") >= 1,
        "a non-terminal task is polled"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn round_trip_v03() {
    let agent = MockAgent::start(Flavor::V03).await;
    agent.script().working_polls = 1;
    let out = send(&agent.url(), input(), Budget::from_secs(10))
        .await
        .unwrap();
    assert_eq!(out, answer());
    assert_eq!(count(&agent, "message/send"), 1, "exactly one send");
    let sent = agent
        .requests()
        .into_iter()
        .find(|r| r.method == "message/send")
        .unwrap();
    assert_eq!(sent.data, Some(json!({"query": "x"})));
    assert_eq!(sent.a2a_version, None, "v0.3 sends no A2A-Version header");
    assert!(
        count(&agent, "tasks/get") >= 1,
        "a non-terminal task is polled"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn card_503_then_200() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().card_failures = 2;
    let out = send(&agent.url(), input(), Budget::from_secs(10))
        .await
        .unwrap();
    assert_eq!(out, answer());
}

#[tokio::test(flavor = "multi_thread")]
async fn message_with_data_part_no_poll() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_message = Some(json!({
        "messageId": "m2", "role": "ROLE_AGENT",
        "parts": [{"data": {"answer": 1}, "mediaType": "application/json"}]
    }));
    let out = send(&agent.url(), input(), Budget::from_secs(10))
        .await
        .unwrap();
    assert_eq!(out, answer());
    assert_eq!(count(&agent, "GetTask"), 0, "a message reply is not polled");
}

async fn run_err(agent: &MockAgent, secs: u64) -> Error {
    send(&agent.url(), input(), Budget::from_secs(secs))
        .await
        .expect_err("expected the run to fail")
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_task_names_state_and_text() {
    let agent = MockAgent::start(Flavor::V03).await;
    agent.script().final_state = Some("failed".into());
    agent.script().status_text = Some("model unavailable".into());
    match run_err(&agent, 10).await {
        Error::Task { state, text } => {
            assert_eq!(state, "failed");
            assert_eq!(text, "model unavailable");
        }
        other => panic!("expected Task, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn input_required_and_auth_required_are_not_polled() {
    for (flavor, state) in [
        (Flavor::V1, "input-required"),
        (Flavor::V03, "auth-required"),
    ] {
        let agent = MockAgent::start(flavor).await;
        agent.script().final_state = Some(state.into());
        agent.script().working_polls = 0;
        // The send answers with the final state directly; the client must not poll it.
        agent.script().send_message = None;
        let err = run_err(&agent, 10).await;
        assert!(matches!(err, Error::Task { .. }), "{state}: {err:?}");
        assert_eq!(
            count(&agent, "GetTask") + count(&agent, "tasks/get"),
            0,
            "{state}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn unspecified_state_is_protocol_error() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().final_state = Some("unspecified".into());
    assert!(matches!(run_err(&agent, 10).await, Error::Protocol(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn completed_with_text_only_artifacts_is_no_artifact() {
    let agent = MockAgent::start(Flavor::V03).await;
    agent.script().artifacts =
        Some(json!([{"artifactId": "a", "parts": [{"kind": "text", "text": "hi"}]}]));
    assert!(matches!(run_err(&agent, 10).await, Error::NoArtifact(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn json_rpc_error_carries_code_and_message() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::Rpc(-32602, "bad params".into()));
    match run_err(&agent, 10).await {
        Error::Rpc { code, message } => {
            assert_eq!(code, -32602);
            assert_eq!(message, "bad params");
        }
        other => panic!("expected Rpc, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn code_32009_is_version_not_supported() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::Rpc(-32009, "no such version".into()));
    assert!(matches!(
        run_err(&agent, 10).await,
        Error::VersionNotSupported
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn mismatched_id_is_protocol_error() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::MismatchedId);
    assert!(matches!(run_err(&agent, 10).await, Error::Protocol(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn http_500_names_the_status() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::Status(500));
    match run_err(&agent, 10).await {
        Error::Http { status, .. } => assert_eq!(status, 500),
        other => panic!("expected Http, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn html_200_is_rejected_by_content_type() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::Html);
    assert!(matches!(run_err(&agent, 10).await, Error::ContentType(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn oversized_body_is_too_large() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::Oversized);
    assert!(matches!(run_err(&agent, 10).await, Error::TooLarge));
}

#[tokio::test(flavor = "multi_thread")]
async fn grpc_only_card_sends_nothing() {
    let agent = MockAgent::start(Flavor::V1).await;
    let card = json!({
        "name": "mock",
        "supportedInterfaces": [
            {"url": "http://127.0.0.1:1/grpc", "protocolBinding": "GRPC", "protocolVersion": "1.0"},
            {"url": "http://127.0.0.1:1/rest", "protocolBinding": "HTTP+JSON", "protocolVersion": "1.0"}
        ]
    });
    agent.script().card_override = Some(("application/json".into(), card.to_string()));
    assert!(matches!(run_err(&agent, 10).await, Error::NoInterface(_)));
    assert!(agent.requests().is_empty(), "no request reaches the agent");
}

#[tokio::test(flavor = "multi_thread")]
async fn hang_hits_the_deadline() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::Hang);
    let started = std::time::Instant::now();
    assert!(matches!(run_err(&agent, 2).await, Error::Timeout(2)));
    assert!(started.elapsed() < std::time::Duration::from_secs(4));
}

#[tokio::test(flavor = "multi_thread")]
async fn working_forever_hits_the_deadline() {
    let agent = MockAgent::start(Flavor::V03).await;
    agent.script().working_polls = u32::MAX;
    let started = std::time::Instant::now();
    assert!(matches!(run_err(&agent, 2).await, Error::Timeout(2)));
    assert!(started.elapsed() < std::time::Duration::from_secs(4));
}

#[tokio::test(flavor = "multi_thread")]
async fn card_never_ready_names_timeout_and_url() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().card_failures = u32::MAX;
    match run_err(&agent, 1).await {
        Error::Card { url, reason } => {
            assert!(url.ends_with("/.well-known/agent-card.json"), "{url}");
            assert!(reason.contains("timed out"), "{reason}");
        }
        other => panic!("expected Card, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn card_body_that_is_not_a_card_fails_at_once() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().card_override = Some(("application/json".into(), "not json".into()));
    assert!(matches!(run_err(&agent, 10).await, Error::Card { .. }));
}

#[tokio::test(flavor = "multi_thread")]
async fn text_only_message_reply_is_no_artifact() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_message = Some(json!({
        "messageId": "m2", "role": "ROLE_AGENT", "parts": [{"text": "just words"}]
    }));
    assert!(matches!(run_err(&agent, 10).await, Error::NoArtifact(_)));
    assert_eq!(count(&agent, "GetTask"), 0, "a message reply is not polled");
}

#[tokio::test(flavor = "multi_thread")]
async fn message_reply_takes_first_object_data_part() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_message = Some(json!({
        "messageId": "m2", "role": "ROLE_AGENT",
        "parts": [
            {"data": [1], "mediaType": "application/json"},
            {"data": {"answer": 1}, "mediaType": "application/json"}
        ]
    }));
    let out = send(&agent.url(), input(), Budget::from_secs(10))
        .await
        .unwrap();
    assert_eq!(out, answer());
}

#[tokio::test(flavor = "multi_thread")]
async fn first_artifact_with_object_data_part_is_used() {
    let agent = MockAgent::start(Flavor::V03).await;
    agent.script().artifacts = Some(json!([
        {"artifactId": "a", "parts": [{"kind": "data", "data": [1, 2]}]},
        {"artifactId": "b", "parts": [{"kind": "data", "data": {"from": "b"}}]}
    ]));
    let out = send(&agent.url(), input(), Budget::from_secs(10))
        .await
        .unwrap();
    assert_eq!(out, json!({"from": "b"}).as_object().cloned().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn deadline_spans_card_and_send() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().card_delay = Some(std::time::Duration::from_secs(1));
    agent.script().send_fault = Some(Fault::Hang);
    let started = std::time::Instant::now();
    assert!(matches!(run_err(&agent, 2).await, Error::Timeout(2)));
    let elapsed = started.elapsed();
    assert!(
        elapsed >= std::time::Duration::from_millis(1900)
            && elapsed < std::time::Duration::from_millis(2800),
        "card and send share one 2 s budget, got {elapsed:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn non_json_body_with_json_content_type_is_protocol_error() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::BadJson);
    assert!(matches!(run_err(&agent, 10).await, Error::Protocol(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn canceled_and_rejected_end_with_task_error() {
    for (flavor, state) in [
        (Flavor::V1, "canceled"),
        (Flavor::V03, "canceled"),
        (Flavor::V1, "rejected"),
        (Flavor::V03, "rejected"),
    ] {
        let agent = MockAgent::start(flavor).await;
        agent.script().final_state = Some(state.into());
        match run_err(&agent, 10).await {
            Error::Task { state: got, .. } => {
                assert!(
                    got.to_ascii_uppercase()
                        .contains(&state.to_ascii_uppercase()),
                    "{got}"
                )
            }
            other => panic!("{state}: expected Task, got {other:?}"),
        }
        assert_eq!(
            count(&agent, "GetTask") + count(&agent, "tasks/get"),
            0,
            "{state}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rpc_error_on_http_400_is_surfaced_as_rpc() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(Fault::RpcStatus(400, -32602, "bad params".into()));
    match run_err(&agent, 10).await {
        Error::Rpc { code, message } => {
            assert_eq!(code, -32602);
            assert_eq!(message, "bad params");
        }
        other => panic!("expected Rpc, got {other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn output_file_is_mode_0644() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.json");
    write_output(&path, &answer()).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644);
}
