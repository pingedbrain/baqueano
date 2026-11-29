# a2a-client Specification

## Purpose

The `baqueano-a2a` client: a CLI (`baqueano-a2a send`) that a module script calls to send one JSON request to an A2A agent and write the first JSON artifact of the result to a file. It negotiates A2A v1.0 (JSON-RPC) from the agent card, with v0.3 (JSON-RPC) as fallback. It is the client side of the image contract in `module-contract`. Wire field names not verified against a reference server are marked "per design" and are fixed in the design document.

## Verification checks

| ID | Kind | Command / name |
|----|------|----------------|
| A-unit | test (offline) | wire-type unit tests: serde round trips for v1.0 and v0.3 cards, send responses (task and message), task states, data parts |
| A-cli | test (offline) | bin tests via `CARGO_BIN_EXE_baqueano-a2a`: usage errors, input validation, exit codes |
| A-rt-v1 | test (offline) | round trip against an in-process v1.0 mock server on `127.0.0.1:0`, including a non-terminal task followed by `completed` |
| A-rt-v03 | test (offline) | round trip against an in-process v0.3 mock server on `127.0.0.1:0`, including a non-terminal task followed by `completed` |
| A-msg | test (offline) | send answered with a Message (v1.0 `message`, v0.3 `kind:"message"`): with a JSON-object data part exits `0` and writes it; without one exits `1` with "no JSON artifact" |
| A-fail | test (offline) | mock fixtures for timeout, failed task, no JSON artifact, unsupported card, JSON-RPC error, non-JSON and oversized responses: each exits non-zero with a message |
| A-pkg | verify (static) | `cargo package -p baqueano-a2a --list` contains no `tests/` path; `scripts/release/check.sh` exits 0 |
| A-lint | verify (CI) | CI lint, test, `cargo deny`, `cargo machete` pass; no new workspace dependency |

## Requirements

### Requirement: CLI usage

The binary `baqueano-a2a` MUST provide the subcommand `send` with the required options `--agent URL`, `--input FILE` and `--output FILE`, and the optional `--timeout SECS` with default `60`. `SECS` MUST be an integer from `1` to `86400`. Missing required options, unknown options, an out-of-range or non-integer timeout, and an unparseable agent URL (anything other than an `http` or `https` URL with a host) MUST be usage errors: the client MUST print usage to stderr and exit `2` without performing any network request or writing `--output`.

#### Scenario: Required options missing (A-cli)
- GIVEN `baqueano-a2a send --agent http://127.0.0.1:1 --input in.json` without `--output`
- WHEN the client runs
- THEN it prints usage naming `--output` to stderr, exits `2`, and opens no connection

#### Scenario: Invalid timeout (A-cli)
- GIVEN `--timeout 0` or `--timeout abc`
- THEN the client exits `2` with a message naming `--timeout`

#### Scenario: Non-HTTP agent URL (A-cli)
- GIVEN `--agent file:///agent/x` or `--agent not-a-url`
- THEN the client exits `2` with a message naming `--agent`

#### Scenario: No subcommand
- GIVEN `baqueano-a2a` run with no arguments
- THEN it prints usage to stderr and exits `2`

### Requirement: Input validation before any request

The `--input` file MUST be read and validated before any network request. It MUST be a file containing a single JSON object. An unreadable file, a file that is not valid JSON, or valid JSON whose top-level value is not an object MUST cause exit `2` with a message naming the file and the problem. The client MUST NOT print the file's content in the message.

#### Scenario: Input is not an object (A-cli)
- GIVEN an input file containing `[1, 2]`
- WHEN the client runs
- THEN it exits `2`, names the input file and "JSON object", and sends no request

#### Scenario: Input file missing (A-cli)
- GIVEN `--input` names a file that does not exist
- THEN it exits `2` and names the file

### Requirement: Agent card polling

The client MUST fetch `{agent}/.well-known/agent-card.json`, where `{agent}` is the `--agent` URL with its path trailing slash normalised. It MUST retry while the response is not HTTP 200 or the connection fails, until the card returns HTTP 200 or the overall deadline expires. A HTTP 200 response whose body is not a valid agent card MUST NOT be retried: it MUST fail with exit `1`.

#### Scenario: Card available after a delay (A-rt-v1)
- GIVEN a mock agent whose card returns `503` for the first two requests and `200` afterwards
- WHEN the client runs within its timeout
- THEN it polls until the `200` and continues with the send

#### Scenario: Card never ready (A-fail)
- GIVEN an agent whose card never returns `200`
- WHEN the client runs with `--timeout 1`
- THEN it exits `1` after about one second, and the message names the timeout and the card URL without credentials

#### Scenario: Card body is not a card (A-fail)
- GIVEN the card returns `200` with a body that is not JSON
- THEN the client exits `1` on the first response without retrying

### Requirement: Interface negotiation

From the card, the client MUST select a JSON-RPC interface in this order:

1. A v1.0 interface: a card with `supportedInterfaces` containing an entry whose protocol version is `1.0` and whose protocol binding is `JSONRPC`. When several match, the first in card order is used.
2. A v0.3 interface: a v0.3 card (top-level `protocolVersion` beginning with `0.3`, default `0.3.0` when absent, and transport `JSONRPC`, taken from `url` or from `additionalInterfaces`).

The client MUST prefer a v1.0 interface over a v0.3 interface when both are present. The client MUST NOT select HTTP+JSON or gRPC bindings; they are out of scope. When neither interface is found, the client MUST exit `1` with a message that names the offered protocol versions and bindings, and MUST NOT send a request.

Exact card field names and the v0.3 `kind`/`blocking` fields are "per design" until verified against the reference v0.3 sample (see proposal risks).

#### Scenario: v1.0 preferred over v0.3 (A-rt-v1)
- GIVEN a card that lists a v1.0 JSON-RPC interface and a v0.3 interface
- WHEN the client negotiates
- THEN it uses the v1.0 interface

#### Scenario: v0.3 fallback (A-rt-v03)
- GIVEN a v0.3 card with top-level `url` and `preferredTransport` `JSONRPC`
- WHEN the client negotiates
- THEN it uses the v0.3 methods (`message/send`, `tasks/get`)

#### Scenario: No supported interface (A-fail)
- GIVEN a card that lists only a `GRPC` binding and `HTTP+JSON` bindings
- WHEN the client negotiates
- THEN it exits `1` with a message naming the unsupported bindings, and sends no request to the agent endpoint

### Requirement: Send one message

After negotiation the client MUST send exactly one message request whose message has `role` user and exactly one part: a data part whose payload is the JSON object read from `--input`. The v1.0 request MUST use the JSON-RPC method `SendMessage`; the v0.3 request MUST use `message/send`. The request MUST ask for a blocking result (v1.0: no `returnImmediately`; v0.3: blocking configuration per design). The client MUST set a per-request HTTP timeout no longer than the time left before the overall deadline.

Field names of the data part and the v1.0 `params` object are "per design".

#### Scenario: Request carries the input (A-rt-v1)
- GIVEN an input object `{"query": "x"}`
- WHEN the client sends
- THEN the mock server receives one message with one data part whose payload equals `{"query": "x"}`

#### Scenario: Exactly one send (A-rt-v03)
- GIVEN a send that returns a non-terminal task
- THEN the client sends no second message request; it only polls the task

### Requirement: Result and task polling

If the send response is a task in a non-terminal state (`submitted` or `working`), the client MUST poll the task (v1.0 `GetTask`, v0.3 `tasks/get`) with a growing delay (capped at 2 seconds) until the task reaches a state listed in the terminal-state requirement or the overall deadline expires. The client MUST NOT poll more often than once per 100 milliseconds.

A send response that is a message rather than a task (v1.0 `message`, v0.3 `kind:"message"`) MUST be accepted when the message has a data part whose payload is a JSON object: the client uses that payload as the output and exits `0` without polling. Such a message is a legal A2A reply; simple agents answer with a Message, and the client is needed for non-Rust runtimes. A message without a JSON-object data part MUST exit `1` with a "no JSON artifact" message.

#### Scenario: Non-terminal then completed (A-rt-v1, A-rt-v03)
- GIVEN a mock whose first task poll returns `working` and whose second returns `completed` with a JSON artifact
- WHEN the client runs
- THEN it polls twice, writes the artifact, and exits `0`

#### Scenario: Message with JSON data part (A-msg)
- GIVEN a send response that is a message whose first data part is the JSON object `{"answer": 1}`
- WHEN the client runs
- THEN `--output` contains `{"answer":1}` followed by a newline, no poll is sent, and the client exits `0`

#### Scenario: Message without JSON data part (A-msg)
- GIVEN a send response that is a message with only text parts
- THEN the client exits `1` with a message stating that no JSON artifact was returned, and `--output` does not exist

### Requirement: Terminal and interrupted states

The client MUST handle task states as follows:

| State (v1.0 / v0.3) | Client behaviour | Exit |
|---|---|---|
| `TASK_STATE_COMPLETED` / `completed` | read first artifact | `0` on success |
| `TASK_STATE_FAILED` / `failed` | stop; message names the state and the task's status text if any | `1` |
| `TASK_STATE_CANCELED` / `canceled` | stop; message names the state | `1` |
| `TASK_STATE_REJECTED` / `rejected` | stop; message names the state | `1` |
| `TASK_STATE_INPUT_REQUIRED` / `input-required` | stop without polling; the client cannot answer. Message says input was required | `1` |
| `TASK_STATE_AUTH_REQUIRED` / `auth-required` | stop without polling; the client has no credentials flow. Message says authentication was required | `1` |
| any other value, including `UNSPECIFIED` and `unknown` | protocol error | `1` |

The status text, when printed, MUST be truncated to a bounded length (per design) and MUST NOT be logged with headers or the request body.

#### Scenario: Failed task (A-fail)
- GIVEN a task that completes with state `failed` and status text "model unavailable"
- WHEN the client runs
- THEN it exits `1` and the message names `failed` and includes the status text

#### Scenario: Input required is not polled (A-fail)
- GIVEN a send response in state `input-required`
- THEN the client exits `1` immediately and sends no further task poll

#### Scenario: Unknown state (A-fail)
- GIVEN a task in state `TASK_STATE_UNSPECIFIED`
- THEN the client exits `1` with a protocol error message

### Requirement: Output artifact

On `completed`, the client MUST take the first artifact of the task that has a data part, and use that data part's payload as the output. When the send returned a message instead of a task, the client MUST take the first data part of that message in the same way. The payload MUST be a JSON object (the same shape as the input, per the module I/O contract); otherwise the client exits `1` with a "no JSON artifact" message.

The output MUST be written atomically: the client writes to a temporary file in the same directory as `--output`, flushes it, and renames it over `--output`. On any failure, the temporary file MUST be removed and `--output` MUST NOT be created or changed. The output file MUST contain the JSON object followed by a single newline.

#### Scenario: Artifact written (A-rt-v1, A-rt-v03)
- GIVEN a completed task whose first artifact has a JSON object data part
- WHEN the client runs
- THEN `--output` contains that object as JSON, the client exits `0`, and no temporary file remains in the output directory

#### Scenario: No data part (A-fail)
- GIVEN a completed task whose artifacts contain only text parts
- THEN the client exits `1` with "no JSON artifact"; `--output` does not exist

#### Scenario: Write fails (A-cli)
- GIVEN `--output` names a directory that does not exist
- WHEN the task completed successfully
- THEN the client exits `1` naming the output path and leaves no partial file

### Requirement: JSON-RPC and HTTP errors

A JSON-RPC response containing an `error` member MUST cause exit `1`, and the message MUST include the error code and message text (bounded in length). A response that contains both `result` and `error`, or whose `id` does not match the request, MUST be a protocol error with exit `1`. A v1.0 `VersionNotSupportedError` response MUST be reported as an unsupported version. A non-2xx HTTP status on a JSON-RPC post MUST cause exit `1`, naming the status code.

#### Scenario: JSON-RPC error (A-fail)
- GIVEN a mock that replies to `SendMessage` with a JSON-RPC error code and message
- WHEN the client runs
- THEN it exits `1` and the message includes the code and the message text

#### Scenario: Mismatched id (A-fail)
- GIVEN a response whose `id` differs from the request
- THEN the client exits `1` with a protocol error

#### Scenario: HTTP 500 on send (A-fail)
- GIVEN the send endpoint returns `500`
- THEN the client exits `1` and names the status code

### Requirement: Non-JSON and oversized responses

The client MUST reject a JSON-RPC response whose body is not valid JSON, or whose `Content-Type` is not JSON, with exit `1`. The client MUST read response bodies with a maximum size (per design); a body that exceeds it MUST be rejected with exit `1` without buffering the whole body in memory. The message MUST NOT include the response body except as a short bounded excerpt.

#### Scenario: HTML error page (A-fail)
- GIVEN a send endpoint that returns `text/html` with a `200` status
- THEN the client exits `1` with a message naming the content type

#### Scenario: Oversized body (A-fail)
- GIVEN a mock that streams a body larger than the configured maximum
- THEN the client exits `1` after reading no more than the maximum plus one chunk

### Requirement: Overall deadline

`--timeout` MUST bound the whole run: card polling, the send, and all task polls share one deadline that starts when the process starts. When the deadline expires at any point, the client MUST stop, exit `1`, and print a message stating the timeout in seconds. The client MUST NOT write `--output` after the deadline has expired.

#### Scenario: Timeout during polling (A-fail)
- GIVEN a task that stays `working` forever and `--timeout 2`
- WHEN the client runs
- THEN it exits `1` in about 2 seconds with a message naming the timeout

#### Scenario: Timeout spans card and send (A-fail)
- GIVEN a card that becomes ready after 1 second and a send that hangs, with `--timeout 2`
- THEN the total run ends at about 2 seconds, not 2 seconds after the card became ready

### Requirement: Exit codes

The client MUST use these exit codes:

| Code | Meaning |
|---|---|
| `0` | success; `--output` written |
| `1` | runtime failure: timeout, negotiation failure, unsuccessful or interrupted task, protocol error, HTTP or JSON-RPC error, no JSON artifact, output write failure |
| `2` | usage or input error, before any request |

Every non-zero exit MUST print one line to stderr that names the failure. A panic MUST NOT be the way any failure is reported.

#### Scenario: Success (A-rt-v1)
- GIVEN a successful round trip
- THEN exit code is `0` and stderr is empty apart from optional progress lines

#### Scenario: Runtime failure (A-fail)
- GIVEN a failed task
- THEN exit code is `1`

#### Scenario: Usage error (A-cli)
- GIVEN a missing `--input`
- THEN exit code is `2`

### Requirement: Credentials are not logged

The client MUST NOT print or log HTTP headers, request bodies, response bodies (beyond the bounded excerpt allowed above), or the `userinfo` part of the agent URL. Any URL shown in a message MUST have its `userinfo` and query string removed. The client MUST NOT read credentials from the environment in this change; authentication is out of scope.

#### Scenario: Agent URL with userinfo (A-cli)
- GIVEN `--agent http://user:secret@127.0.0.1:1`
- WHEN the card cannot be reached before the deadline
- THEN the message shows `http://127.0.0.1:1` and does not contain `secret`

### Requirement: Round trip against both versions in CI

CI MUST run the round-trip tests against an in-process v1.0 mock server and an in-process v0.3 mock server, both bound to `127.0.0.1:0`. Each mock MUST return one non-terminal task before `completed`. The tests MUST NOT need API keys, Docker, or network access beyond loopback.

#### Scenario: Both versions pass (A-rt-v1, A-rt-v03)
- GIVEN CI with no secrets and no network beyond loopback
- WHEN `cargo test -p baqueano-a2a` runs
- THEN both round-trip tests pass and write the expected artifact

## Open questions

Resolved in design (no longer open): the v1.0 `params` names, data-part JSON keys, v0.3 `kind` and `blocking` fields, the response size limit and status-text limit, and the mock fixtures' source (proposal risk: check against the official v0.3 sample before merge).
