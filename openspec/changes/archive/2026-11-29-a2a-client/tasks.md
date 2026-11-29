# Tasks: A2A client (`baqueano-a2a`)

Strict TDD: every implementation task is preceded by a failing-test task. Tests run offline (loopback only). Lints: `unwrap`/`expect`/`panic`/`indexing_slicing` are denied; no panics on external input. Global gate for every task: `cargo fmt --all -- --check` and `cargo clippy --all-targets -- -D warnings` pass.

## Phase 1: crate skeleton and metadata

- [x] 1.1 Create `crates/baqueano-a2a/Cargo.toml` with `version.workspace`, `description`, `readme = "README.md"`, `keywords`, `categories`, `include = ["/src", "/README.md"]`, `[[bin]] name = "baqueano-a2a"`. Deps only from workspace: `clap reqwest serde serde_json tempfile thiserror tokio`; dev-deps `axum tokio`. Create empty `src/lib.rs` (`//!` doc) and `src/main.rs` (`fn main() {}`) and `README.md` stub.
  - Files: `crates/baqueano-a2a/Cargo.toml`, `src/lib.rs`, `src/main.rs`, `README.md`, root `Cargo.lock`.
  - Accept: `cargo build -p baqueano-a2a --locked` (or without `--locked` once, then commit the lock diff); `cargo tree -p baqueano-a2a -d` shows no new duplicate of a workspace dep.
- [x] 1.2 Add the crate to the root `[workspace]` (already `crates/*`; confirm) and run `scripts/release/check.sh`.
  - Accept: `scripts/release/check.sh` exits 0.

## Phase 2: wire types and negotiation (unit tests red, then green)

- [x] 2.1 RED: write unit tests in `src/card.rs` and `src/wire.rs` `#[cfg(test)]` modules: negotiation table (v1 only; v0.3 only via top-level `url`; both present, v1 wins; v1 card with a `0.3` JSONRPC entry gives V03; gRPC/HTTP+JSON only gives `NoInterface` listing offered pairs); state mapping for all v1 and v0.3 names, including `TASK_STATE_UNSPECIFIED` and `unknown` as protocol errors; data-part pick (`data` key in v1, `kind:"data"` in v0.3); envelope checks (id mismatch, both `result` and `error`). Fixtures are the spec-example JSON literals from design.md.
  - Files: `src/card.rs`, `src/wire.rs`.
  - Accept: `cargo test -p baqueano-a2a --lib` fails to compile or fails on these tests (record the red output).
- [x] 2.2 GREEN: implement `Card` (tolerant, all `Option`), `Endpoint { url, version }`, `negotiate`, `Version { V1, V03 }`, `Task`, state mapping, data-part pick, envelope check, and the `Error` enum (thiserror) in `src/lib.rs`.
  - Files: `src/card.rs`, `src/wire.rs`, `src/lib.rs`.
  - Accept: `cargo test -p baqueano-a2a --lib` passes; `cargo clippy -p baqueano-a2a --all-targets -- -D warnings` passes.

## Phase 3: envelope, state and data-part edge handling

- [x] 3.1 RED: unit tests for `redact(&Url)` (removes userinfo and query, keeps `http://127.0.0.1:1`), for the message-reply extraction (v1 `message` with JSON-object data part returns object; v0.3 `kind:"message"` likewise; text-only message gives `NoArtifact`), and for the bounded-excerpt helper (200-char cut).
  - Files: `src/lib.rs`, `src/wire.rs`.
  - Accept: `cargo test -p baqueano-a2a --lib` shows these as failing.
- [x] 3.2 GREEN: implement `redact`, message-reply extraction, and the excerpt helper.
  - Files: `src/lib.rs`, `src/wire.rs`.
  - Accept: `cargo test -p baqueano-a2a --lib` passes.

## Phase 4: HTTP layer and bounded reads (unit tests red, then green)

- [x] 4.1 RED: unit tests for bounded body read (a stream larger than `MAX_BODY` = 8 MiB stops after at most limit plus one chunk, using a local fake stream if practical), content-type check (`text/html` rejected, `application/json` accepted), and backoff sequence (100 ms doubling, capped at 2 s).
  - Files: `src/http.rs`.
  - Accept: `cargo test -p baqueano-a2a --lib` fails on these.
- [x] 4.2 GREEN: implement `src/http.rs`: `Client::builder().build()`, `read_bounded`, `check_json_content_type`, `poll_card` (retry non-200 and connect errors, no retry on invalid 200 body), `rpc()` (POST with `A2A-Version: 1.0` header for V1 only, `serde_json::to_vec`, `from_slice` on bounded bytes), `backoff`. Map transport errors with `without_url()`.
  - Files: `src/http.rs`, `src/lib.rs`.
  - Accept: `cargo test -p baqueano-a2a --lib` passes; clippy passes.

## Phase 5: axum mock servers (test support, no product code)

- [x] 5.1 Write `tests/common/mod.rs`: `MockAgent` with a v1.0 router and a v0.3 router on `127.0.0.1:0`. Shared `Arc<Mutex<Script>>` holds card failure count, poll-state sequence (`working` then final), final task or message, optional forced responses (RPC error, `-32009`, HTTP 500, `text/html`, oversized body, hang). Log received requests (method, id, data part payload) for assertions. Card served at `/.well-known/agent-card.json`; v0.3 card at root with `protocolVersion` `0.3.0`.
  - Files: `tests/common/mod.rs`.
  - Accept: `cargo test -p baqueano-a2a --no-run` compiles.

## Phase 6: lib round trip (red, then green)

- [x] 6.1 RED: `tests/lib.rs` tests calling `baqueano_a2a::send(...)`: `round_trip_v1` and `round_trip_v03` (each with one `working` poll then `completed` with a JSON artifact; assert the logged request carries one data part equal to the input and that only one send was made); `card_503_then_200`; `message_with_data_part_no_poll`.
  - Files: `tests/lib.rs`.
  - Accept: `cargo test -p baqueano-a2a --test lib` fails (red) because `send` is not yet implemented or behaves wrongly.
- [x] 6.2 GREEN: implement `pub async fn send(agent, input, deadline)` in `src/lib.rs`: card poll, negotiate, one send, poll loop (min 100 ms, capped 2 s, stops on terminal or non-terminal-free), artifact extraction, returns the object.
  - Files: `src/lib.rs`.
  - Accept: `cargo test -p baqueano-a2a --test lib` passes for these tests.

## Phase 7: failure cases (red, then green)

- [x] 7.1 RED: `tests/lib.rs` cases, each asserting the error variant: `failed` task with status text "model unavailable" (Task error names `failed` and the text); `input-required` and `auth-required` not polled; `TASK_STATE_UNSPECIFIED` protocol error; `completed` with text-only artifacts (NoArtifact); JSON-RPC error with code and message; `-32009` maps to `VersionNotSupported`; mismatched id; HTTP 500 names status; `text/html` 200; oversized 9 MiB body; no-interface card (gRPC/HTTP+JSON only) sends no send request; hang with `--timeout`-equivalent deadline of 2 s returns `Timeout`.
  - Files: `tests/lib.rs`.
  - Accept: `cargo test -p baqueano-a2a --test lib` shows these failing.
- [x] 7.2 GREEN: make each case pass in `src/lib.rs` and `src/http.rs`, with bounded messages and no bodies, headers, or userinfo in output.
  - Files: `src/lib.rs`, `src/http.rs`, `src/wire.rs`.
  - Accept: `cargo test -p baqueano-a2a --test lib` passes; `cargo test -p baqueano-a2a` passes.

## Phase 8: CLI, atomic write and exit codes (red, then green)

- [x] 8.1 RED: `tests/cli.rs` (`CARGO_BIN_EXE_baqueano-a2a` via `spawn_blocking(Command::output)`): no args exits 2; missing `--output` exits 2 and names it with no connection; `--timeout 0` and `abc` exit 2 naming `--timeout`; `file:///agent/x` and `not-a-url` exit 2 naming `--agent`; input `[1, 2]` exits 2 naming "JSON object" and sends nothing; missing input file exits 2; v1 and v0.3 round trips exit 0 with `--output` equal to the object plus newline; output directory missing exits 1 and leaves no file; no temp file left in output directory after success or failure; `--agent http://user:secret@127.0.0.1:1` with `--timeout 1` message omits `secret`; `--timeout 1` wall time about 1 s; message reply with data part exits 0.
  - Files: `tests/cli.rs`.
  - Accept: `cargo test -p baqueano-a2a --test cli` fails (red).
- [x] 8.2 GREEN: implement `src/main.rs` with clap `send` subcommand (`--agent`, `--input`, `--output`, `--timeout` default 60, positive integer), input validation before any request, deadline `Instant` at start, `ExitCode` mapping (0 / 1 / 2), and `write_output` in `src/lib.rs` using `tempfile::NamedTempFile::new_in(parent)`, write, `sync_all`, `persist`. Print `baqueano-a2a: {e}` on failure. Ensure no write after deadline.
  - Files: `src/main.rs`, `src/lib.rs`.
  - Accept: `cargo test -p baqueano-a2a` passes (lib and cli).

## Phase 9: documentation

- [x] 9.1 Write `crates/baqueano-a2a/README.md`: usage line, `--timeout` default, the v1.0 and v0.3 negotiation order, the message-reply rule, the exit code table, and the note that auth is out of scope. English only; no private paths or maintainer names.
  - Files: `crates/baqueano-a2a/README.md`.
  - Accept: `scripts/release/check.sh` exits 0; a case-insensitive grep for the old project name in `crates/baqueano-a2a` prints nothing.
- [x] 9.2 Add a one-line `baqueano-a2a` entry to the crate list in root `README.md` if that list exists; otherwise skip and note it in the apply report.
  - Files: `README.md`.
  - Accept: `grep -n baqueano-a2a README.md` shows the entry (or the apply report states the list does not exist).
- [x] 9.3 Check `docs/module-contract.md` for the client reference. If it names the client, adjust wording to match the message-reply rule; otherwise make no change.
  - Files: `docs/module-contract.md` (only if needed).
  - Accept: `grep -n "baqueano-a2a" docs/module-contract.md` consistent with the spec.

## Phase 10: roadmap tick

- [x] 10.1 Tick the ROADMAP item `- [ ] A small A2A client for module scripts that negotiates v1.0 or v0.3 from the agent card.` (line 56) to `[x]`. Do not touch the `baqueano-runtime` item.
  - Files: `ROADMAP.md`.
  - Accept: `grep -n "A small A2A client" ROADMAP.md` shows `[x]`.

## Phase 11: final verification

- [x] 11.1 Run the full gate: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace --locked`.
  - Accept: all three exit 0.
- [x] 11.2 Run `cargo deny check`, `cargo machete`, `scripts/release/check.sh`, `cargo package --workspace --locked`.
  - Accept: all exit 0; `cargo package -p baqueano-a2a --list` shows no `tests/` path.
- [x] 11.3 Private-material grep over the committed diff: no old project name, no host paths (home or data directory prefixes), no maintainer name in `crates/baqueano-a2a`, `openspec/changes/a2a-client`, `ROADMAP.md`.
  - Accept: a `git grep` for the old project name and for the home and data path prefixes, restricted to the new files, prints nothing.
- [x] 11.4 Confirm no new workspace dependency: `git diff -- Cargo.toml` shows no `[workspace.dependencies]` addition.
  - Accept: diff is empty for that section.

## Phase 12: archive (deferred to sdd-archive, not apply)

- [x] 12.1 Update `openspec/specs/release-pipeline/spec.md`: Purpose line 5 "three crates" to every publishable workspace crate (four: `baqueano-lineage`, `baqueano-mcp`, `baqueano-replay`, `baqueano-a2a`); verification row R-crates and scenario "Three crates published" to the four-crate wording from the delta spec.
  - Files: `openspec/specs/release-pipeline/spec.md`.
  - Accept: `grep -n -i "three crates" openspec/specs/release-pipeline/spec.md` prints nothing.
- [x] 12.2 Update the "three crates" wording in `ROADMAP.md` line 46 and in `site/src/content/docs/docs/roadmap.md` line 49 (same sentence, mirror) to every published crate.
  - Files: `ROADMAP.md`, `site/src/content/docs/docs/roadmap.md`.
  - Accept: `grep -rn -i "three crates" ROADMAP.md site/src/content/docs/docs/roadmap.md` prints nothing.
- [x] 12.3 Merge the `a2a-client` delta into `openspec/specs/a2a-client/spec.md` (new capability) and the `release-pipeline` delta into the main spec, then archive the change folder.
  - Accept: `openspec/changes/archive/` contains the dated folder; `openspec/specs/a2a-client/spec.md` exists.
- [x] 12.4 Maintainer (not automated): the first crates.io publish of `baqueano-a2a` needs the bootstrap `CARGO_REGISTRY_TOKEN`; then add a trusted publisher.
  - Accept: recorded in the archive report only.
