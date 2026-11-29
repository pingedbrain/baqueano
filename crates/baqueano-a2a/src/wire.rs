//! Wire model shared by v1.0 and v0.3: one tolerant `Task`, plus a `Version` adapter for the
//! differences (method names, state names, data-part shape, send-result wrapper).

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::Error;

/// Protocol version spoken on the negotiated endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    V1,
    V03,
}

/// Task states the client acts on. Unknown or unspecified names are protocol errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Submitted,
    Working,
    Completed,
    Failed,
    Canceled,
    Rejected,
    InputRequired,
    AuthRequired,
}

impl TaskState {
    /// `submitted` and `working` are polled; every other state is final for the client.
    pub fn is_pollable(self) -> bool {
        matches!(self, Self::Submitted | Self::Working)
    }
}

/// A task as returned by either version. Only the fields the client reads are modelled.
#[derive(Debug, Deserialize)]
pub struct Task {
    pub id: String,
    pub status: Status,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Deserialize)]
pub struct Status {
    pub state: String,
    #[serde(default)]
    pub message: Option<Message>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Message {
    #[serde(default)]
    pub parts: Vec<Value>,
}

#[derive(Debug, Deserialize)]
pub struct Artifact {
    #[serde(default)]
    pub parts: Vec<Value>,
}

/// The `result` of a send: a task, or a direct message reply.
#[derive(Debug)]
pub enum SendReply {
    Task(Task),
    Message(Message),
}

impl Message {
    /// Joins the text parts, for status messages shown to the user.
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl Version {
    pub fn send_method(self) -> &'static str {
        match self {
            Self::V1 => "SendMessage",
            Self::V03 => "message/send",
        }
    }

    pub fn get_method(self) -> &'static str {
        match self {
            Self::V1 => "GetTask",
            Self::V03 => "tasks/get",
        }
    }

    /// Maps a wire state name for this version. Anything else is a protocol error.
    pub fn state(self, raw: &str) -> Result<TaskState, Error> {
        let state = match (self, raw) {
            (Self::V1, "TASK_STATE_SUBMITTED") | (Self::V03, "submitted") => TaskState::Submitted,
            (Self::V1, "TASK_STATE_WORKING") | (Self::V03, "working") => TaskState::Working,
            (Self::V1, "TASK_STATE_COMPLETED") | (Self::V03, "completed") => TaskState::Completed,
            (Self::V1, "TASK_STATE_FAILED") | (Self::V03, "failed") => TaskState::Failed,
            (Self::V1, "TASK_STATE_CANCELED") | (Self::V03, "canceled") => TaskState::Canceled,
            (Self::V1, "TASK_STATE_REJECTED") | (Self::V03, "rejected") => TaskState::Rejected,
            (Self::V1, "TASK_STATE_INPUT_REQUIRED") | (Self::V03, "input-required") => {
                TaskState::InputRequired
            }
            (Self::V1, "TASK_STATE_AUTH_REQUIRED") | (Self::V03, "auth-required") => {
                TaskState::AuthRequired
            }
            _ => {
                let shown: String = raw.chars().take(64).collect();
                return Err(Error::Protocol(format!(
                    "unrecognized task state '{shown}'"
                )));
            }
        };
        Ok(state)
    }

    fn is_data_part(self, part: &Value) -> bool {
        match self {
            Self::V1 => part.get("data").is_some(),
            Self::V03 => part.get("kind").and_then(Value::as_str) == Some("data"),
        }
    }

    /// Payload of the first data part in `parts` whose payload is a JSON object, if any.
    pub fn first_data(self, parts: &[Value]) -> Option<&Value> {
        parts
            .iter()
            .filter(|p| self.is_data_part(p))
            .filter_map(|p| p.get("data"))
            .find(|d| d.is_object())
    }
}

fn decode<T: DeserializeOwned>(value: Value, what: &str) -> Result<T, Error> {
    serde_json::from_value(value).map_err(|e| Error::Protocol(format!("malformed {what}: {e}")))
}

/// Decodes the `result` of a send. v1.0 wraps it as `{"task": ...}` or `{"message": ...}`;
/// v0.3 returns the object with `kind` set to `task` or `message`.
pub fn parse_send_reply(version: Version, mut result: Value) -> Result<SendReply, Error> {
    match version {
        Version::V1 => {
            if let Some(task) = result.get_mut("task").map(Value::take) {
                decode(task, "task").map(SendReply::Task)
            } else if let Some(message) = result.get_mut("message").map(Value::take) {
                decode(message, "message").map(SendReply::Message)
            } else {
                Err(Error::Protocol(
                    "send result has neither task nor message".into(),
                ))
            }
        }
        Version::V03 => {
            if result.get("kind").and_then(Value::as_str) == Some("message") {
                decode(result, "message").map(SendReply::Message)
            } else {
                decode(result, "task").map(SendReply::Task)
            }
        }
    }
}

/// Decodes a `GetTask` / `tasks/get` result, which is a bare task in both versions.
pub fn parse_task(_version: Version, result: Value) -> Result<Task, Error> {
    decode(result, "task")
}

/// The output of a message or artifact parts list: its first data part, which must be an object.
pub fn output_from_parts(
    version: Version,
    parts: &[Value],
) -> Result<serde_json::Map<String, Value>, Error> {
    version
        .first_data(parts)
        .and_then(Value::as_object)
        .cloned()
        .ok_or(Error::NoArtifact("no data part holds a JSON object"))
}

/// The output of a completed task: the first artifact that has a data part.
pub fn task_output(version: Version, task: &Task) -> Result<serde_json::Map<String, Value>, Error> {
    match task
        .artifacts
        .iter()
        .find(|a| version.first_data(&a.parts).is_some())
    {
        Some(artifact) => output_from_parts(version, &artifact.parts),
        None => Err(Error::NoArtifact("completed task has no data part")),
    }
}

/// Checks a JSON-RPC response envelope for request id `id` and returns its `result`.
pub fn check_envelope(response: &Value, id: u64) -> Result<Value, Error> {
    if response.get("id") != Some(&Value::from(id)) {
        return Err(Error::Protocol(
            "response id does not match the request".into(),
        ));
    }
    match (response.get("result"), response.get("error")) {
        (Some(_), Some(_)) => Err(Error::Protocol("response has both result and error".into())),
        (None, Some(error)) => {
            let code = error
                .get("code")
                .and_then(Value::as_i64)
                .unwrap_or_default();
            if code == -32009 {
                return Err(Error::VersionNotSupported);
            }
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Err(Error::Rpc {
                code,
                message: crate::excerpt(message),
            })
        }
        (Some(result), None) => Ok(result.clone()),
        (None, None) => Err(Error::Protocol(
            "response has neither result nor error".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn v1_state_names_map() {
        assert_eq!(
            Version::V1.state("TASK_STATE_SUBMITTED").expect("ok"),
            TaskState::Submitted
        );
        assert_eq!(
            Version::V1.state("TASK_STATE_WORKING").expect("ok"),
            TaskState::Working
        );
        assert_eq!(
            Version::V1.state("TASK_STATE_COMPLETED").expect("ok"),
            TaskState::Completed
        );
        assert_eq!(
            Version::V1.state("TASK_STATE_FAILED").expect("ok"),
            TaskState::Failed
        );
        assert_eq!(
            Version::V1.state("TASK_STATE_CANCELED").expect("ok"),
            TaskState::Canceled
        );
        assert_eq!(
            Version::V1.state("TASK_STATE_REJECTED").expect("ok"),
            TaskState::Rejected
        );
        assert_eq!(
            Version::V1.state("TASK_STATE_INPUT_REQUIRED").expect("ok"),
            TaskState::InputRequired
        );
        assert_eq!(
            Version::V1.state("TASK_STATE_AUTH_REQUIRED").expect("ok"),
            TaskState::AuthRequired
        );
    }

    #[test]
    fn v03_state_names_map() {
        assert_eq!(
            Version::V03.state("submitted").expect("ok"),
            TaskState::Submitted
        );
        assert_eq!(
            Version::V03.state("working").expect("ok"),
            TaskState::Working
        );
        assert_eq!(
            Version::V03.state("completed").expect("ok"),
            TaskState::Completed
        );
        assert_eq!(Version::V03.state("failed").expect("ok"), TaskState::Failed);
        assert_eq!(
            Version::V03.state("canceled").expect("ok"),
            TaskState::Canceled
        );
        assert_eq!(
            Version::V03.state("rejected").expect("ok"),
            TaskState::Rejected
        );
        assert_eq!(
            Version::V03.state("input-required").expect("ok"),
            TaskState::InputRequired
        );
        assert_eq!(
            Version::V03.state("auth-required").expect("ok"),
            TaskState::AuthRequired
        );
    }

    #[test]
    fn unspecified_and_unknown_are_protocol_errors() {
        assert!(matches!(
            Version::V1.state("TASK_STATE_UNSPECIFIED"),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            Version::V03.state("unknown"),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            Version::V1.state("completed"),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            Version::V03.state("TASK_STATE_COMPLETED"),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn data_part_is_detected_per_version() {
        let v1_parts = vec![
            json!({"text": "hi"}),
            json!({"data": {"answer": 1}, "mediaType": "application/json"}),
        ];
        assert_eq!(
            Version::V1.first_data(&v1_parts),
            Some(&json!({"answer": 1}))
        );
        let v03_parts = vec![
            json!({"kind": "text", "text": "hi"}),
            json!({"kind": "data", "data": {"answer": 2}}),
        ];
        assert_eq!(
            Version::V03.first_data(&v03_parts),
            Some(&json!({"answer": 2}))
        );
        assert_eq!(
            Version::V1.first_data(&[json!({"text": "only text"})]),
            None
        );
    }

    #[test]
    fn envelope_accepts_result_with_matching_id() {
        let resp = json!({"jsonrpc": "2.0", "id": 1, "result": {"ok": true}});
        assert_eq!(check_envelope(&resp, 1).expect("ok"), json!({"ok": true}));
    }

    #[test]
    fn envelope_rejects_mismatched_id() {
        let resp = json!({"jsonrpc": "2.0", "id": 7, "result": {}});
        assert!(matches!(check_envelope(&resp, 1), Err(Error::Protocol(_))));
    }

    #[test]
    fn envelope_rejects_result_and_error_together() {
        let resp =
            json!({"jsonrpc": "2.0", "id": 1, "result": {}, "error": {"code": -1, "message": "x"}});
        assert!(matches!(check_envelope(&resp, 1), Err(Error::Protocol(_))));
    }

    #[test]
    fn envelope_maps_rpc_error_and_version_not_supported() {
        let rpc =
            json!({"jsonrpc": "2.0", "id": 1, "error": {"code": -32602, "message": "bad params"}});
        match check_envelope(&rpc, 1) {
            Err(Error::Rpc { code, message }) => {
                assert_eq!(code, -32602);
                assert_eq!(message, "bad params");
            }
            other => panic!("expected Rpc, got {other:?}"),
        }
        let v = json!({"jsonrpc": "2.0", "id": 1, "error": {"code": -32009, "message": "nope"}});
        assert!(matches!(
            check_envelope(&v, 1),
            Err(Error::VersionNotSupported)
        ));
    }

    #[test]
    fn send_reply_v1_task_wrapper_and_message() {
        let task = json!({"task": {"id": "t1", "status": {"state": "TASK_STATE_WORKING"}}});
        assert!(
            matches!(parse_send_reply(Version::V1, task), Ok(SendReply::Task(t)) if t.id == "t1")
        );
        let msg = json!({"message": {"messageId": "m2", "role": "ROLE_AGENT", "parts": []}});
        assert!(matches!(
            parse_send_reply(Version::V1, msg),
            Ok(SendReply::Message(_))
        ));
    }

    #[test]
    fn send_reply_v03_kind_task_and_message() {
        let task = json!({"kind": "task", "id": "t1", "status": {"state": "completed"}});
        assert!(matches!(
            parse_send_reply(Version::V03, task),
            Ok(SendReply::Task(_))
        ));
        let msg = json!({"kind": "message", "messageId": "m2", "role": "agent", "parts": []});
        assert!(matches!(
            parse_send_reply(Version::V03, msg),
            Ok(SendReply::Message(_))
        ));
    }

    #[test]
    fn get_task_v1_is_bare_task() {
        let task = json!({"id": "t1", "status": {"state": "TASK_STATE_COMPLETED"}, "artifacts": [{"parts": [{"data": {"a": 1}}]}]});
        let t = parse_task(Version::V1, task).expect("bare task parses");
        assert_eq!(t.artifacts.len(), 1);
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn message_reply_with_object_data_part_yields_object() {
        let v1 = Message {
            parts: vec![
                json!({"text": "hi"}),
                json!({"data": {"answer": 1}, "mediaType": "application/json"}),
            ],
        };
        assert_eq!(
            output_from_parts(Version::V1, &v1.parts).expect("object"),
            json!({"answer": 1}).as_object().cloned().expect("obj")
        );
        let v03 = Message {
            parts: vec![json!({"kind": "data", "data": {"answer": 2}})],
        };
        assert_eq!(
            output_from_parts(Version::V03, &v03.parts).expect("object"),
            json!({"answer": 2}).as_object().cloned().expect("obj")
        );
    }

    #[test]
    fn text_only_message_is_no_artifact() {
        let m = Message {
            parts: vec![json!({"text": "just words"})],
        };
        assert!(matches!(
            output_from_parts(Version::V1, &m.parts),
            Err(Error::NoArtifact(_))
        ));
    }

    #[test]
    fn non_object_data_part_is_no_artifact() {
        let parts = vec![json!({"data": [1, 2]})];
        assert!(matches!(
            output_from_parts(Version::V1, &parts),
            Err(Error::NoArtifact(_))
        ));
    }

    #[test]
    fn task_output_takes_first_artifact_with_a_data_part() {
        let task = Task {
            id: "t".into(),
            status: Status {
                state: "completed".into(),
                message: None,
            },
            artifacts: vec![
                Artifact {
                    parts: vec![json!({"kind": "text", "text": "x"})],
                },
                Artifact {
                    parts: vec![json!({"kind": "data", "data": {"n": 3}})],
                },
            ],
        };
        assert_eq!(
            task_output(Version::V03, &task).expect("object"),
            json!({"n": 3}).as_object().cloned().expect("obj")
        );
        let no_data = Task {
            id: "t".into(),
            status: Status {
                state: "completed".into(),
                message: None,
            },
            artifacts: vec![],
        };
        assert!(matches!(
            task_output(Version::V03, &no_data),
            Err(Error::NoArtifact(_))
        ));
    }
}
