# Design: A2A client (`baqueano-a2a`)

## Technical Approach

One new crate, `crates/baqueano-a2a`: a lib (one tolerant wire model plus a `Version` adapter, card negotiation, HTTP calls, one `thiserror` enum) and a thin bin (clap, input check, deadline, atomic write, exit code). It is built on workspace `reqwest`, `serde_json` and `tokio`, so there are no new workspace dependencies. The design implements `specs/a2a-client/spec.md`. Every wire name below was checked against primary sources (see Sources).

## Architecture Decisions

| Topic | Options | Decision and rationale |
|---|---|---|
| Wire types | separate types per version; one model with adapters | **One model.** `Task{id, status{state, message}, artifacts[{parts: Vec<Value>}]}` has the same camelCase names in both versions. A `enum Version { V1, V03 }` supplies the differences in `match` arms: method names, message JSON, state strings, how a data part is detected, and how the send result is wrapped. |
| Blocking | non-blocking + poll; blocking + poll | **Blocking** (spec). v1 omits `configuration` (`returnImmediately` defaults to false). v0.3 sends `"configuration":{"blocking":true}`. The client polls whenever the result is non-terminal anyway. |
| Deadline | per-phase timeouts; one deadline | **One `tokio::time::Instant`** set at process start. `timeout_at(deadline, send(..))` wraps the whole run, and every request gets `.timeout(deadline - now)`. The output is written only if `now < deadline`. |
| Backoff | fixed; exponential | Starts at **100 ms, doubles, capped at 2 s**. Card polling and task polling use the same helper. |
| Size cap | `bytes()`; chunked read | **8 MiB** (`MAX_BODY`), read with a `Response::chunk()` loop that stops past the limit. Status and error text is cut to 200 chars. No response body is ever printed. |
| Output write | hand-rolled `.tmp` + rename (replay); `tempfile` | **`tempfile::NamedTempFile::new_in(parent)`**, then write, `sync_all`, `persist(output)`. The temp file is removed on drop, so every failure path cleans up. `tempfile` is already a workspace dependency. |
| JSON body | reqwest `json` feature | Not enabled in the workspace, so the client sends `serde_json::to_vec` with `Content-Type: application/json` and parses bounded bytes with `from_slice`. |
| HTTP client | `Client::new()` | `Client::builder().build()?`, because `new()` panics. Errors use `reqwest::Error::without_url()` (as replay does) so credentials stay out of messages. |
| `anyhow`, `tracing` | include | **Skipped.** The bin only prints `Error`'s Display, and machete would flag unused crates. Add them when the bin has more than one error source. |
| Message id | uuid crate | `format!("baqueano-a2a-{pid}-{nanos}")` from std. |

### Negotiation (first match wins)

1. `supportedInterfaces[i]` with `protocolBinding` equal to `JSONRPC` (ignoring case) and a `protocolVersion` whose major.minor is `1.0` gives **V1**.
2. `supportedInterfaces[i]`, JSONRPC, `0.3` gives **V03**. This lets one v1 card list a `/v03` endpoint.
3. The card has a top-level `url` and `protocolVersion` (default `"0.3.0"`) starts with `0.3`. If `preferredTransport` (default `JSONRPC`) is JSONRPC, use `url`. Otherwise use the first `additionalInterfaces[{url, transport:"JSONRPC"}]` entry. Either gives **V03**.
4. Anything else is `NoInterface`, listing the offered `version/binding` pairs.

Interface URLs are resolved with `card_url.join(url)`, which also handles relative URLs. The card URL is `agent` with a trailing `/` added, joined with `.well-known/agent-card.json`. All three steps read one tolerant `Card` struct (all fields `Option`, unknown fields ignored).

### States

| v1 | v0.3 | Result |
|---|---|---|
| `TASK_STATE_SUBMITTED`, `_WORKING` | `submitted`, `working` | poll |
| `_COMPLETED` | `completed` | first data part in artifact order, which must be an object |
| send result is a Message (v1 `message`, v0.3 `kind:"message"`) | same | first data part of the message, which must be an object: output and exit 0 with no poll; otherwise `NoArtifact` (exit 1) |
| `_FAILED`, `_CANCELED`, `_REJECTED`, `_INPUT_REQUIRED`, `_AUTH_REQUIRED` | kebab equivalents | `Error::Task` |
| anything else (`_UNSPECIFIED`, `unknown`) | | `Error::Protocol` |

A data part is a part with a `data` key in v1, or `kind:"data"` in v0.3.

## Data Flow

    main: parse CLI ──(exit 2)── read input object ──(exit 2)
      │ deadline = now + timeout
      ▼ timeout_at(deadline):
    GET card (retry non-200/connect) → negotiate → POST send (id 1)
      → task non-terminal? → sleep(backoff) → POST get (id n) ↺
      → data object ─→ now<deadline? → NamedTempFile → persist → exit 0

## File Changes

| File | Action | Description |
|---|---|---|
| `crates/baqueano-a2a/Cargo.toml` | Create | metadata below; deps `clap reqwest serde serde_json tempfile thiserror tokio(+time)`; dev `axum tokio` |
| `crates/baqueano-a2a/src/lib.rs` | Create | `Error`, `pub async fn send(agent:&Url, input:Map, deadline:Instant) -> Result<Map,Error>`, `write_output`, `redact(&Url)` |
| `crates/baqueano-a2a/src/card.rs` | Create | `Card`, `Endpoint{url, version}`, `negotiate` |
| `crates/baqueano-a2a/src/wire.rs` | Create | `Version` adapter, `Task`, JSON-RPC envelope check (id match, result xor error) |
| `crates/baqueano-a2a/src/http.rs` | Create | bounded body read, content-type check, card poll, `rpc()` |
| `crates/baqueano-a2a/src/main.rs` | Create | clap `send`, input validation, `ExitCode` |
| `crates/baqueano-a2a/README.md` | Create | usage, versions, exit codes |
| `crates/baqueano-a2a/tests/{common/mod.rs,lib.rs,cli.rs}` | Create | mocks and tests |
| `Cargo.lock`, `ROADMAP.md`, `README.md` (crate list) | Modify | new member; tick the client item |

```toml
version = "0.1.0"  # shared release version
description = "Minimal A2A client (JSON-RPC, protocol v1.0 and v0.3) for baqueano Nextflow agent modules."
readme = "README.md"
keywords = ["a2a", "agents", "nextflow", "json-rpc", "cli"]
categories = ["command-line-utilities", "network-programming"]
include = ["/src", "/README.md"]
```

`release.yml` already runs `cargo publish --workspace`, so no workflow change is needed.

## Interfaces / Contracts

```rust
#[derive(Debug, thiserror::Error)]
pub enum Error {
    Timeout(u64), Card { url: String, reason: String }, NoInterface(String),
    Http { url: String, status: u16 }, Transport(reqwest::Error), ContentType(String),
    TooLarge, Protocol(String), Rpc { code: i64, message: String }, VersionNotSupported,
    Task { state: String, text: String }, NoArtifact(&'static str),
    Output { path: PathBuf, source: std::io::Error },
}
```

JSON-RPC error code `-32009` maps to `VersionNotSupported`. Exit codes: clap errors and input errors use `Cli::command().error(..).exit()` (replay pattern), which exits 2. Any `Error` prints `baqueano-a2a: {e}` and exits 1. Success exits 0.

### Wire examples (verified)

v1 card (`/.well-known/agent-card.json`, other required fields omitted):
```json
{"name":"x","description":"x","version":"0.1.0","capabilities":{},"defaultInputModes":["application/json"],"defaultOutputModes":["application/json"],"skills":[],
 "supportedInterfaces":[{"url":"http://127.0.0.1:8080/","protocolBinding":"JSONRPC","protocolVersion":"1.0"}]}
```
v0.3 card:
```json
{"name":"x","description":"x","version":"0.1.0","capabilities":{},"defaultInputModes":["application/json"],"defaultOutputModes":["application/json"],"skills":[],
 "protocolVersion":"0.3.0","url":"http://127.0.0.1:8080/","preferredTransport":"JSONRPC"}
```
v1 send (header `A2A-Version: 1.0`):
```json
{"jsonrpc":"2.0","id":1,"method":"SendMessage","params":{"message":{"messageId":"m1","role":"ROLE_USER","parts":[{"data":{"q":"x"},"mediaType":"application/json"}]}}}
```
v1 response (GetTask `result` is the bare Task, without the `task` wrapper):
```json
{"jsonrpc":"2.0","id":1,"result":{"task":{"id":"t1","contextId":"c1","status":{"state":"TASK_STATE_COMPLETED"},
 "artifacts":[{"artifactId":"a1","parts":[{"data":{"answer":1},"mediaType":"application/json"}]}]}}}
```
v1 get: `{"jsonrpc":"2.0","id":2,"method":"GetTask","params":{"id":"t1"}}`

v1 send answered with a Message (`SendMessageResponse` oneof `task|message`; accepted when a data part is an object):
```json
{"jsonrpc":"2.0","id":1,"result":{"message":{"messageId":"m2","role":"ROLE_AGENT","parts":[{"data":{"answer":1},"mediaType":"application/json"}]}}}
```

v0.3 send (no `A2A-Version` header; `data` must be an object):
```json
{"jsonrpc":"2.0","id":1,"method":"message/send","params":{"message":{"kind":"message","messageId":"m1","role":"user","parts":[{"kind":"data","data":{"q":"x"}}]},"configuration":{"blocking":true}}}
```
v0.3 response (send and get both return the Task directly; a send may instead return `kind:"message"`, which is accepted when its data part is an object and is NoArtifact otherwise):
```json
{"jsonrpc":"2.0","id":1,"result":{"kind":"task","id":"t1","contextId":"c1","status":{"state":"completed"},
 "artifacts":[{"artifactId":"a1","parts":[{"kind":"data","data":{"answer":1}}]}]}}
```
v0.3 get: `{"jsonrpc":"2.0","id":2,"method":"tasks/get","params":{"id":"t1"}}`

## Testing Strategy (strict TDD)

| Layer | What | Approach |
|---|---|---|
| Unit (in `src/`) | negotiation table (v1 only, v0.3 only, both, v1 card with a 0.3 entry, gRPC-only), state mapping, data-part pick, envelope (id mismatch, both members), `redact`, bounded read | spec-example JSON literals as fixtures |
| Lib (`tests/lib.rs`) | `send()` against mocks: round trip per version, 503-then-200 card, working-then-completed, failed/input-required/unspecified, message reply with data part (exit 0) and without (NoArtifact), RPC error, `-32009`, HTTP 500, `text/html`, 9 MiB body, hang plus deadline | `tests/common`: axum `Router` per version on `127.0.0.1:0`, with `Arc<Mutex<Script>>` state (card failures, poll states, final task) and a log of received requests |
| Bin (`tests/cli.rs`) | exit 0/1/2, usage, `--timeout 0`, `file://` agent, `[1,2]` input, missing input, output dir missing, no temp file left, userinfo redacted, `--timeout 1` wall time | `CARGO_BIN_EXE_baqueano-a2a` through `spawn_blocking(Command::output)` in a `multi_thread` tokio test |
| Package | no `tests/` in `cargo package -p baqueano-a2a --list`; `scripts/release/check.sh` | CI |

## Migration / Rollout

No migration is required. The first crates.io publish needs the maintainer's bootstrap token (state.yaml rollout).

## Open Questions

- [ ] The runtime change must confirm the `/v03` layout. Negotiation rule 2 supports a v0.3 entry inside a v1 card, and rule 3 supports a separate v0.3 card.

## Implementation notes

Deviations from the design as built (verify S1 and review fixes). The behaviour meets the spec.

- No `tokio::time::timeout_at` wrapper. The deadline is a `Budget` struct (`src/http.rs`) over `std::time::Instant`; `send()` takes `&Budget` rather than an `Instant`. Each HTTP request is given the time left as its per-request timeout, and the card, send and poll loops check the budget before each step.
- `--timeout` is bounded to `1..=86400` (`MAX_TIMEOUT_SECS`). Values outside that range are usage errors (exit `2`). `Budget::from_secs` clamps, and the deadline uses `checked_add`, so a large value cannot panic.
- Interface URLs from the card are resolved with `Url::join` against the agent base (the agent URL with a trailing `/`), the same base as the card URL. Relative interface URLs therefore resolve under the agent path, not the host root.
- The output is the first data part whose payload is a JSON object, taken from the first artifact that has one, or from a message reply. Data parts with non-object payloads are skipped.
- A non-2xx JSON-RPC response that carries a JSON-RPC `error` envelope is reported as an RPC or version error, not as a bare HTTP error.
- `--input` is capped at 8 MiB (usage error, exit `2`). The output file is created with mode `0644` on unix.
- Known gap (verify S2): body-read timeouts in `fetch_card` and `rpc` map to a transport error, not a timeout. Exit code is still `1`.

## Sources (fetched 2026-11-29)

- `raw.githubusercontent.com/a2aproject/A2A/v1.0.0/specification/a2a.proto`: `SendMessageConfiguration.return_immediately` (L143-161), `Task`, `TaskState`, `Part` oneof `text/raw/url/data` + `media_type` (L224-243), `Role`, `AgentInterface`, `SendMessageRequest{tenant,message,configuration,metadata}`, `GetTaskRequest{id,history_length}`, `SendMessageResponse` oneof `task|message`. v1.0.1 changes only the tenant comments.
- `.../v1.0.0/docs/specification.md`: §3.6.1 (`A2A-Version`; an empty header means 0.3), §5.4 (`-32009`), §5.5 (camelCase; ProtoJSON enum names `ROLE_USER`, `TASK_STATE_*`), §8.5 sample card, §9.1-9.4 (PascalCase methods, `GetTask` params), migration appendix (`{"data":{..},"mediaType":"application/json"}` replaces `kind:"data"`).
- `.../v0.3.0/specification/json/a2a.json`: `SendMessageRequest.method` const `message/send`, `GetTaskRequest` `tasks/get`, `TaskQueryParams{id, historyLength}`, `MessageSendConfiguration.blocking`, `Message.kind` const `message`, role `agent|user`, `DataPart{kind:"data", data: object}`, `Task.kind` const `task`, `TaskState` kebab enum, `SendMessageSuccessResponse.result` anyOf Task|Message, `AgentCard` `url`/`preferredTransport` (default JSONRPC)/`protocolVersion` (default `0.3.0`)/`additionalInterfaces[{url,transport}]`.
- `a2a-lf` 0.4.3 (official `a2aproject/a2a-rs`): `lib.rs` `VERSION="1.0"`, `SVC_PARAM_VERSION="A2A-Version"`; `jsonrpc.rs` `SendMessage`/`GetTask`; `types.rs` Part serializes `data` + `mediaType`, `returnImmediately`, `SendMessageResponse` as a `task`/`message` map.
