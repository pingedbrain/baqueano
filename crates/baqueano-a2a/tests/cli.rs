//! Binary tests: exit codes, usage errors, input validation, atomic output, redaction.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::{Flavor, MockAgent};

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

async fn run(args: Vec<String>) -> Run {
    tokio::task::spawn_blocking(move || {
        let out = Command::new(env!("CARGO_BIN_EXE_baqueano-a2a"))
            .args(args)
            .output()
            .expect("binary runs");
        Run {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    })
    .await
    .expect("join")
}

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).expect("write fixture");
    path
}

fn send_args(agent: &str, input: &Path, output: &Path) -> Vec<String> {
    vec![
        "send".into(),
        "--agent".into(),
        agent.into(),
        "--input".into(),
        input.display().to_string(),
        "--output".into(),
        output.display().to_string(),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn no_arguments_is_usage_error() {
    let r = run(vec![]).await;
    assert_eq!(r.code, 2);
    assert!(r.stdout.is_empty(), "usage goes to stderr");
    assert!(r.stderr.contains("Usage"), "{}", r.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_output_names_it_and_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let args = vec![
        "send".into(),
        "--agent".into(),
        "http://127.0.0.1:1/".into(),
        "--input".into(),
        input.display().to_string(),
    ];
    let r = run(args).await;
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("--output"), "{}", r.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_timeout_names_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    for bad in ["0", "abc"] {
        let mut args = send_args("http://127.0.0.1:1/", &input, &out);
        args.extend(["--timeout".into(), bad.into()]);
        let r = run(args).await;
        assert_eq!(r.code, 2, "timeout {bad}");
        assert!(r.stderr.contains("--timeout"), "{}", r.stderr);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn non_http_agent_names_agent() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    for bad in ["file:///agent/x", "not-a-url"] {
        let r = run(send_args(bad, &input, &out)).await;
        assert_eq!(r.code, 2, "agent {bad}");
        assert!(r.stderr.contains("--agent"), "{}", r.stderr);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn input_that_is_not_an_object_sends_nothing() {
    let agent = MockAgent::start(Flavor::V1).await;
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "[1, 2]");
    let out = dir.path().join("out.json");
    let r = run(send_args(agent.base.as_str(), &input, &out)).await;
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("JSON object"), "{}", r.stderr);
    assert!(r.stderr.contains("in.json"), "{}", r.stderr);
    assert!(agent.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_input_file_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("absent.json");
    let out = dir.path().join("out.json");
    let r = run(send_args("http://127.0.0.1:1/", &input, &out)).await;
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("absent.json"), "{}", r.stderr);
}

async fn round_trip(flavor: Flavor) {
    let agent = MockAgent::start(flavor).await;
    agent.script().working_polls = 1;
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", r#"{"query": "x"}"#);
    let out = dir.path().join("out.json");
    let r = run(send_args(agent.base.as_str(), &input, &out)).await;
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "{\"answer\":1}\n");
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        leftovers.len(),
        2,
        "only input and output remain: {leftovers:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn round_trip_v1_exits_0_and_writes_output() {
    round_trip(Flavor::V1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn round_trip_v03_exits_0_and_writes_output() {
    round_trip(Flavor::V03).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn message_reply_with_data_part_exits_0() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_message = Some(serde_json::json!({
        "messageId": "m2", "role": "ROLE_AGENT",
        "parts": [{"data": {"answer": 1}, "mediaType": "application/json"}]
    }));
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    let r = run(send_args(agent.base.as_str(), &input, &out)).await;
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "{\"answer\":1}\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_output_directory_exits_1_and_writes_nothing() {
    let agent = MockAgent::start(Flavor::V1).await;
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("no-such-dir").join("out.json");
    let r = run(send_args(agent.base.as_str(), &input, &out)).await;
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("no-such-dir"), "{}", r.stderr);
    assert!(!out.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn credentials_in_agent_url_are_not_printed() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    let mut args = send_args("http://user:secret@127.0.0.1:1", &input, &out);
    args.extend(["--timeout".into(), "1".into()]);
    let started = Instant::now();
    let r = run(args).await;
    assert_eq!(r.code, 1);
    assert!(!r.stderr.contains("secret"), "{}", r.stderr);
    assert!(!r.stderr.contains("user:"), "{}", r.stderr);
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[tokio::test(flavor = "multi_thread")]
async fn timeout_one_second_ends_about_then() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    let mut args = send_args("http://127.0.0.1:1/", &input, &out);
    args.extend(["--timeout".into(), "1".into()]);
    let started = Instant::now();
    let r = run(args).await;
    let elapsed = started.elapsed();
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("timed out"), "{}", r.stderr);
    assert!(
        elapsed >= Duration::from_millis(900) && elapsed < Duration::from_secs(3),
        "{elapsed:?}"
    );
    assert!(!out.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn huge_timeout_is_usage_error_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    let mut args = send_args("http://127.0.0.1:1/", &input, &out);
    args.extend(["--timeout".into(), "18446744073709551615".into()]);
    let r = run(args).await;
    assert_eq!(r.code, 2, "stderr: {}", r.stderr);
    assert!(!r.stderr.contains("panicked"), "{}", r.stderr);
    assert!(r.stderr.contains("--timeout"), "{}", r.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn oversized_input_is_usage_error_naming_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("big.json");
    std::fs::write(&input, vec![b'a'; 9 * 1024 * 1024]).unwrap();
    let out = dir.path().join("out.json");
    let r = run(send_args("http://127.0.0.1:1/", &input, &out)).await;
    assert_eq!(r.code, 2, "stderr: {}", r.stderr);
    assert!(r.stderr.contains("8 MiB"), "{}", r.stderr);
    assert!(r.stderr.contains("big.json"), "{}", r.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_json_input_exits_2_and_names_file() {
    let agent = MockAgent::start(Flavor::V1).await;
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{not json");
    let out = dir.path().join("out.json");
    let r = run(send_args(agent.base.as_str(), &input, &out)).await;
    assert_eq!(r.code, 2, "stderr: {}", r.stderr);
    assert!(r.stderr.contains("in.json"), "{}", r.stderr);
    assert!(agent.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn text_only_message_exits_1_and_writes_nothing() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_message = Some(serde_json::json!({
        "messageId": "m2", "role": "ROLE_AGENT", "parts": [{"text": "just words"}]
    }));
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    let r = run(send_args(agent.base.as_str(), &input, &out)).await;
    assert_eq!(r.code, 1, "stderr: {}", r.stderr);
    assert!(r.stderr.contains("no JSON artifact"), "{}", r.stderr);
    assert!(!out.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn canceled_task_exits_1_and_writes_nothing() {
    let agent = MockAgent::start(Flavor::V03).await;
    agent.script().final_state = Some("canceled".into());
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    let r = run(send_args(agent.base.as_str(), &input, &out)).await;
    assert_eq!(r.code, 1, "stderr: {}", r.stderr);
    assert!(r.stderr.contains("canceled"), "{}", r.stderr);
    assert!(!out.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn non_json_body_with_json_content_type_exits_1() {
    let agent = MockAgent::start(Flavor::V1).await;
    agent.script().send_fault = Some(common::Fault::BadJson);
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.json", "{}");
    let out = dir.path().join("out.json");
    let r = run(send_args(agent.base.as_str(), &input, &out)).await;
    assert_eq!(r.code, 1, "stderr: {}", r.stderr);
    assert!(!out.exists());
}
