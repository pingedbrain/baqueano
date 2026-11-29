# Explore: a2a-client (baqueano-a2a)

Status: exploration only. No code written, nothing committed.

## Scope from ROADMAP (v0.2)

- `baqueano-a2a send --agent URL --input FILE --output FILE [--timeout SECS=60]` on PATH in the module image (docs/module-contract.md).
- Negotiates v1.0 or v0.3 from the agent card.
- Done when: a round trip against both a v1.0 and a v0.3 server passes in CI.
- Module side: the script polls `URL/.well-known/agent-card.json` until HTTP 200 (contract), then calls the client. Client exits non-zero on any failure.
- Input is one message with a JSON data part; output is a JSON artifact of the same shape (contract, spec.md).

Workspace facts (Cargo.toml, deny.toml):
- Edition 2024, rust-version 1.88. Lints deny unwrap/expect/panic/indexing_slicing/todo in all crates (`[workspace.lints]`).
- Already-shared deps usable without new entries: `reqwest` 0.13 (rustls, no default features; used by baqueano-replay), `axum` 0.8.9 (used by baqueano-replay), `serde`, `serde_json`, `thiserror` 2, `anyhow`, `clap` 4, `tokio`, `url`, `tracing`.
- deny.toml licenses: Apache-2.0, MIT, BSD, ISC, Unicode-3.0, Zlib, CDLA-Permissive-2.0 only. Any SDK must fit this.
- Crates today: baqueano-lineage, baqueano-mcp, baqueano-replay. Adding `crates/baqueano-a2a` is picked up by `members = ["crates/*"]`.

## Research: A2A wire protocol

Sources: https://a2a-protocol.org/latest/specification/ (v1.0 line), https://a2a-protocol.org/v0.3.0/specification/ (v0.3.0). Cross-checked the v1 shapes against the `a2a-lf` 0.4.3 crate source (official `a2aproject/a2a-rs` repo; downloaded to scratch, grepped, deleted).

| Item | v1.0 | v0.3.0 |
|---|---|---|
| JSON-RPC send | method `SendMessage` (confirmed in a2a-lf `jsonrpc.rs`) | method `message/send` (confirmed by spec summary) |
| JSON-RPC get task | `GetTask` (confirmed in a2a-lf) | `tasks/get` |
| HTTP+JSON send | `POST /message:send` | `POST /v1/message:send` (spec summary; the `/v1` prefix is in the v0.3 REST binding) |
| HTTP+JSON get | `GET /tasks/{id}` | `GET /v1/tasks/{id}` |
| Send result | `SendMessageResponse` oneof: `{"task": Task}` or `{"message": Message}` (no `kind`) | Task or Message, discriminated by `kind` (`"task"` / `"message"`) |
| Task states | `TASK_STATE_SUBMITTED`, `_WORKING`, `_COMPLETED`, `_FAILED`, `_CANCELED`, `_INPUT_REQUIRED`, `_REJECTED`, `_AUTH_REQUIRED`, `_UNSPECIFIED` (confirmed in a2a-lf `types.rs`) | `"submitted"`, `"working"`, `"input-required"`, `"completed"`, `"canceled"`, `"failed"`, `"rejected"`, `"auth-required"`, `"unknown"` |
| Part | fields `text` / `raw` / `url` / `data` / `metadata` / `filename` / `mediaType`. Data part = `data` (any JSON) + `mediaType`. No `kind` discriminator (a2a-lf confirms `mediaType` camelCase) | discriminated by `kind`: `{"kind":"data","data":{...}}`, `{"kind":"text","text":...}` |
| Message | `role`, `parts`, `messageId`, optional `contextId`/`taskId` | `kind:"message"`, `role` `"user"`/`"agent"`, `messageId` required, `parts` |
| Version header | `A2A-Version: 1.0` (Major.Minor, `SVC_PARAM_VERSION` in a2a-lf) | Header not normative in 0.3 spec; treat as absent (see unverified) |
| Unsupported version | `VersionNotSupportedError` | n/a |
| Agent card path | `/.well-known/agent-card.json` | same |
| Agent card versions | `supportedInterfaces[]` (ordered, first preferred): each `{url, protocolBinding, protocolVersion}`, `protocolBinding` one of `JSONRPC`, `GRPC`, `HTTP+JSON` | top level `url`, `preferredTransport` (default `JSONRPC`), `protocolVersion` (default `"0.3.0"`), `additionalInterfaces[{url,transport}]`, `skills` |
| Blocking send | `SendMessageConfiguration.returnImmediately` default false: call blocks until terminal/interrupted | `configuration.blocking` (verify) |

Notes:
- v1 spec 3.6.2: an agent may expose several interfaces, including the same transport with different versions, under the same or different URLs. This is the hook for "one card, two versions".
- v1 spec 3.6.3: clients that need specific features should request specific versions, no silent fallback.
- Minimal client flow (both versions): GET card → choose interface → send (v1: `SendMessage` with data part; v0.3: `message/send`) → if the result is a Task not in a terminal state, poll (v1 `GetTask`, v0.3 `tasks/get`) with backoff until `timeout` → extract first artifact's data part → write JSON to `--output`.

Negotiation rule (proposed):
1. Fetch `{URL}/.well-known/agent-card.json`.
2. If `supportedInterfaces` exists (v1 card): pick the first entry with `protocolVersion` starting `1.0` and `protocolBinding` `JSONRPC` or `HTTP+JSON`. Else if an entry has `protocolVersion` `0.3*`, use it.
3. If the card has top-level `protocolVersion` (v0.3 card): use `url` (or the `additionalInterfaces` entry) with the v0.3 methods.
4. Nothing matches: exit non-zero with a clear error.
Prefer the v1 interface when both exist. Make `--version` an optional override only if the runtime needs it (YAGNI otherwise).

## Research: Rust ecosystem (crates.io, checked 2026-11-29)

| Crate | Version / updated | License | Notes |
|---|---|---|---|
| `a2a-lf` | 0.4.3 (2026-11-26) | Apache-2.0 | v1 types; repo `github.com/a2aproject/a2a-rs` (official A2A project org). ~288k downloads. Speaks v1 only. Transitive deps NOT checked. |
| `a2a-client-lf` | 0.3.0 (2026-11-26) | Apache-2.0 | v1 async client, protocol binding factory. Same repo. |
| `a2a-server-lf` | 0.6.0 (2026-11-26) | Apache-2.0 | v1 server framework. Same repo. |
| `rig-a2a` | 0.47.6 (2026-11-28) | MIT | Serves Rig agents and calls remote A2A agents; built on `a2a-lf` ^0.4, `a2a-client-lf` ^0.3, `a2a-server-lf` ^0.6, axum ^0.8, reqwest ^0.13. Repo `github.com/pingedbrain/rig-contrib`. ~75 downloads, very new. v0.3 support NOT verified. |
| `rig-rmcp` | 0.47.1 (2026-11-25) | MIT | MCP tools as Rig dynamic tools, via `rmcp` ^3.9 (compatible with workspace `rmcp` 3.12). ~168k downloads. |
| `rig-core` | 0.47.1 (2026-11-25) | MIT | Default features `derive`, `rustls`. MCP lives in `rig-rmcp`, not behind a core feature. |
| `a2a-rs` | 0.10.5 (2026-10-20) | MIT | Community Rust impl. Pulls connectrpc, prost, buffa, rustls, optional sqlx. Heavy. |
| `a2a-types` | 0.2.0 (2026-03-27) | MIT | Community, prost/pbjson protobuf types. |
| `a2a-sdk` | 0.7.0 (2025-08-05) | MIT | Unofficial, v0.3 only, stale. |
| `a2a-rust`, `a2a` | 0.1.0 (2026-03 / 2025-04) | Apache/MIT | Tiny or stale. Not candidates. |
| `a2a-protocol` | n/a | n/a | Not on crates.io. |

Observations:
- No single crate covers both v1 and v0.3 client+server. The official SDK is v1-only; the v0.3 options are unofficial and stale.
- rig-a2a serves through `a2a-server-lf` (v1). Serving v0.3 at `/v03` (ROADMAP runtime item) is therefore unverified and may need a hand-written v0.3 layer. This belongs to the runtime change, not this one.

## Recommendation

1. Build the client on a hand-rolled minimal serde model over the workspace `reqwest`. Do not depend on an SDK.
   - Reasons: the client needs only card fetch, send, get, and the two JSON-RPC/REST shapes per version (~a few hundred lines). The official SDK is v1-only, so v0.3 still needs hand-written code. SDK transitive graphs (prost/connectrpc/sqlx) were not checked against deny.toml and would widen the license and advisory surface. Lazy choice: fewest moving parts.
   - Use the workspace `reqwest` (already rustls, no gzip, no system proxy) and set a per-request timeout plus an overall deadline from `--timeout`.
2. Crate layout: one new crate `crates/baqueano-a2a` with a `lib` (wire types for both versions, negotiation, client, thiserror error enum) and a `[[bin]] baqueano-a2a` (clap, anyhow, file I/O, exit codes). Do not share types with the runtime for now: the runtime serves through rig-a2a/a2a-server-lf and would duplicate types. Revisit once the runtime change exists. Plan for crates.io publishing with the other crates (v0.1 release pipeline) when the release is cut.
3. Tests (CI, no keys, no Docker):
   - Unit: serde round trips against fixtures for v1 and v0.3 card, send response (task and message), task states, data part.
   - Integration: two in-process axum 0.8 servers bound to `127.0.0.1:0`, one speaking v1 (`/.well-known/agent-card.json` with `supportedInterfaces`, `SendMessage`, `GetTask`, `POST /message:send`) and one speaking v0.3 (top-level card, `message/send`, `tasks/get`). Run `baqueano-a2a send` via `env!("CARGO_BIN_EXE_baqueano-a2a")` and assert the output artifact. axum is already a workspace dep (used by baqueano-replay), so no new dependency. Add a case where the server returns a non-terminal task first to exercise polling, and one with an unsupported version expecting non-zero exit.
   - No `unwrap`/`expect` in lib code (workspace lints deny them). Check whether CI clippy runs with `--all-targets`, because test code would then be linted too (CI workflows not read in this exploration).

## Runtime: separate change?

Yes. The runtime (`baqueano-runtime`, Rig + rig-rmcp + rig-a2a, v1 at root, v0.3 at `/v03`) is a larger change with its own risks. This change needs to hand the runtime:
- The agreed card layout for `/v03`: whether the root v1 card lists the `/v03` interface in `supportedInterfaces` with `protocolVersion` `0.3`, or whether `/v03/.well-known/agent-card.json` is separate. The negotiation above assumes the former works; confirm with the runtime change.
- The wire fixtures from the integration tests, which the runtime can reuse as its serving conformance tests.

## Risks

- v0.3 details not fully verified from the spec text (see below). Biggest risk: a mismatch with the real v0.3 reference server. Mitigation: a fixture from the official v0.3 sample or the `a2a-sdk` 0.7 v0.3 code before merge.
- The runtime's v0.3 serving may not be covered by rig-a2a/a2a-server-lf (v1 only). This affects the runtime change, not the client.
- rig-a2a is very new (75 downloads) and the repo owner is the same as this project's GitHub org; a runtime change should check its maturity before depending on it.
- Test servers must stay on 127.0.0.1 to keep CI offline.
- `cargo deny` / `cargo machete` not run: no new deps proposed, but if the client is hand-rolled, `reqwest` and `axum` are already allowed.

## Unverified (could not confirm from fetched text)

- v1 JSON-RPC envelope for requests (`{"jsonrpc":"2.0","id":..,"method":"SendMessage","params":{...}}`) and exact `params` field names: spec section 9.3 not in fetched text. Method name confirmed via a2a-lf source.
- v1 data-part exact JSON when serialized (a2a-lf has `mediaType`; `data` key assumed).
- v0.3 `kind` discriminators and whether `configuration.blocking` exists: from a summarized fetch, not verified against the raw JSON schema.
- v0.3 `A2A-Version` header behaviour. One summary says an empty value means 0.3 (spec 1.0 section); the v0.3 spec text did not mention the header. Treat the header as optional and send `A2A-Version: 1.0` only to v1 interfaces.
- Whether rig-a2a serves v0.3 at all.
- Transitive deps of a2a-lf / rig-a2a against deny.toml (not checked).

## Open questions for the user

1. Is the runtime's v0.3 card layout (root vs `/v03` card) decided? It determines the client negotiation edge cases.
2. OK to use hand-rolled types (recommended) rather than `a2a-lf`?
3. Publish `baqueano-a2a` to crates.io in v0.2, or keep it workspace-internal until v0.2 release?

## Sources

- https://a2a-protocol.org/latest/specification/ (v1.0 line; multiple fetches; several sections were truncated in summaries)
- https://a2a-protocol.org/v0.3.0/specification/
- https://crates.io/crates/a2a-lf, /a2a-client-lf, /a2a-server-lf, /rig-a2a, /rig-rmcp, /rig-core, /a2a-rs, /a2a-types, /a2a-sdk (via crates.io API)
- a2a-lf 0.4.3 source (`src/jsonrpc.rs`, `src/types.rs`, `src/lib.rs`) from https://static.crates.io/crates/a2a-lf/a2a-lf-0.4.3.crate (inspected in scratch, removed)

## Next recommended

`sdd-propose` for `a2a-client` (confirm open questions 1-3), then `sdd-spec` (negotiation rules, CLI contract, exit codes) and `sdd-design` (crate layout, test servers). The runtime gets its own change.
