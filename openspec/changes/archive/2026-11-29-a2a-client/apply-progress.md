# Apply progress: a2a-client (phases 1-11)

Strict TDD. Runner: `cargo test -p baqueano-a2a --locked`; workspace: `cargo test --workspace --locked`.

## Phase evidence

| Phase | RED (failing first) | GREEN (passing) |
|---|---|---|
| 1 crate skeleton | n/a (scaffold) | `cargo build -p baqueano-a2a --locked` ok; `scripts/release/check.sh` ok (0.1.0) |
| 2 wire, negotiation | `cargo test -p baqueano-a2a --lib` fails to compile: 80 errors (E0425/E0433, types and fns missing) | 18 lib tests pass (card.rs, wire.rs) |
| 3 redact, excerpt, output extraction | 11 compile errors (`redact`, `excerpt`, `output_from_parts`, `task_output` missing) | 24 lib tests pass |
| 4 HTTP layer | 11 compile errors (`check_json_content_type`, `backoff`, `collect_bounded`, `MAX_BODY`) | 28 lib tests pass |
| 5 mock servers | n/a (test support) | `tests/common/mod.rs` compiles inside a test crate |
| 6 lib round trip | `tests/lib.rs` fails to compile: `Budget`, `send` unresolved | `send()` implemented; 4 round-trip tests pass (v1, v0.3, card 503 then 200, message with data part) |
| 7 failure cases | 15 cases written; **all passed on first run** (see deviations) | 19/19 lib tests pass, incl. timeout (2 s) and card-never-ready (1 s) |
| 8 CLI | `tests/cli.rs` runs against the stub `fn main() {}`: 12 of 12 fail | `main.rs` clap CLI, `write_output` atomic via `tempfile`; 12/12 pass in about 1 s |
| 9 docs | n/a | `crates/baqueano-a2a/README.md` written; `docs/module-contract.md` client line gains the message-reply sentence |
| 10 roadmap | n/a | `ROADMAP.md` item ticked `[x]`; runtime item untouched |
| 11 gates | n/a | see below |

## Gates (phase 11)

- `cargo fmt --all -- --check`: exit 0
- `cargo clippy --all-targets -- -D warnings` (workspace): exit 0
- `cargo test --workspace --locked`: exit 0 (every crate; baqueano-a2a 28 lib + 19 lib-tests + 12 cli)
- `cargo deny check`: exit 0 (advisories, bans, licenses, sources ok)
- `cargo machete`: exit 0 (no unused dependencies)
- `scripts/release/check.sh`: exit 0 (release check ok: 0.1.0)
- `cargo package -p baqueano-a2a --list --locked --allow-dirty`: exit 0; no `tests/` path in the list
- `cargo package --workspace --locked --allow-dirty`: exit 0 (verify builds of all four crates pass; `--no-verify` not used)
- `git diff -- Cargo.toml`: empty (no new workspace dependency)
- Private-material grep: see open items

## Deviations and notes

1. **Phase 7 RED not genuine.** The Phase 6 `send()` already implements the failure paths these tests cover, so all 15 cases passed on first run. They are kept as regression tests. The RED step is recorded as not achieved for 7.1.
2. **Phase 2.2 clippy.** The types and functions were unused until `send()` existed, so `clippy -D warnings` could only pass after Phase 8. It now passes.
3. **`send` signature.** `pub async fn send(agent: &reqwest::Url, input: Map<String, Value>, budget: Budget)`. `Budget { deadline, secs }` is public and re-exported. The deadline is set at process start in `main`. `Error::Timeout` carries the seconds. The design's `Instant` plus `secs` pair is kept as one struct.
4. **Agent URL validation in `main`, not clap.** A usage error prints `--agent <AGENT>: must be an http or https URL with a host` without echoing the value, so credentials are not printed. Timeout errors come from clap (`value_parser`) and do not echo credentials.
5. **Dependencies.** No `url` crate: `reqwest::Url` is used. The crate's `tokio` dependency adds the `time` feature (feature only, no workspace dependency change). Dev-dependencies: `axum`, `tokio`. `tempfile` is a normal dependency (used by `write_output`).
6. **`collect_bounded`** is `#[cfg(test)]`. Production reads stream chunks through `push_bounded`.
7. **Lockfile.** `Cargo.lock` gains the `baqueano-a2a` package. Cargo also reorders existing entries (diff shows moved blocks, no version changes).
8. **Test lint allowances.** `tests/*.rs` and `tests/common/mod.rs` carry `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]`, as the replay tests do.
9. **Task 9.2 (root README crate list).** The root README has no list of all crates. Its "Released as 0.1.0" list names only released crates, and `baqueano-a2a` is not released yet, so nothing was added. Ticked with this note.
10. **Task 9.1 README** includes an install line (`cargo install baqueano-a2a`); it is valid only after the first publish, as with the replay README.

## Open items

- **11.3** private-material grep: the spec example (an absolute file URL under a scratch directory) was changed to `file:///agent/x` by the orchestrator; now clean.
- Files are uncommitted. `cargo package` needed `--allow-dirty`; re-run without it after the commit.
- Phase 12 (archive) not started, as instructed.

## Files changed

- New: `crates/baqueano-a2a/{Cargo.toml,README.md,src/{lib.rs,main.rs,card.rs,wire.rs,http.rs},tests/{lib.rs,cli.rs,common/mod.rs}}`
- Modified: `Cargo.lock`, `ROADMAP.md` (line 56 ticked), `docs/module-contract.md` (client line), `openspec/changes/a2a-client/{tasks.md,state.yaml}`
- New: `openspec/changes/a2a-client/apply-progress.md`

## Review fixes (continuation batch, merged)

Strict TDD. Red was observed for lib tests of items 4, 5 and 6. Items 1, 2, 3 and 7 were written together with their fix, so their RED step was not observed; see deviations.

| Fix | RED (failing first) | GREEN |
|---|---|---|
| 1 relative interface URLs resolve against agent base | Unit test rewritten to agent base `…/agent/` (expects `…/agent/rpc`); lib test `card_url_and_interface_base_follow_the_agent_path` (written with the fix, not run red) | `send()` passes `agent_base(agent)` to `negotiate`; `card_url` derives from the same base |
| 2 invalid interface URL message fixed | unit `invalid_interface_url_error_does_not_echo_the_card_value` (echoed the card string) | fixed message `invalid interface URL in agent card` |
| 3 timeout range and checked deadline | cli `huge_timeout_is_usage_error_not_panic` | `parse_timeout` accepts 1..=86400 (clap exit 2); `checked_add` in `main`; `Budget::from_secs` clamps |
| 4 first object-valued data part | lib `message_reply_takes_first_object_data_part`, `first_artifact_with_object_data_part_is_used` (both failed) | `Version::first_data` filters to object payloads; artifact search uses it |
| 5 non-2xx JSON-RPC envelope | lib `rpc_error_on_http_400_is_surfaced_as_rpc` (got `Http`) | bounded body read; `Rpc`/`VersionNotSupported` surfaced, else `Http` |
| 6 output mode 0644 (unix) | lib `output_file_is_mode_0644` (got 0600) | `set_permissions(0o644)` before `persist` under `cfg(unix)` |
| 7 `--input` capped at 8 MiB | cli `oversized_input_is_usage_error_naming_the_cap` | `take(8 MiB + 1)` read; over cap exits 2 |
| W1 text-only message, no output | lib `text_only_message_reply_is_no_artifact`; cli `text_only_message_exits_1_and_writes_nothing` | covered by existing code |
| W2 deadline spans card and send | lib `deadline_spans_card_and_send` (mock `card_delay` 1 s, send hangs, `--timeout 2`) | covered by existing shared budget |
| W3 invalid JSON input, non-JSON body | cli `invalid_json_input_exits_2_and_names_file`; lib `non_json_body_with_json_content_type_is_protocol_error`; cli `non_json_body_with_json_content_type_exits_1` | covered by existing code |
| W4 canceled and rejected | lib `canceled_and_rejected_end_with_task_error`; cli `canceled_task_exits_1_and_writes_nothing` | covered by existing code |
| W7 host-path wording | grep for old name and host-path prefixes in the change folder and crate: clean | reworded in `apply-progress.md`, `tasks.md`, `verify-report.md` |
| 10 lockfile | `git diff Cargo.lock` showed cargo re-sorting HEAD entries | restored HEAD and inserted only the `baqueano-a2a` block; `--locked` accepts it (+14 lines) |

### Review-fix deviations

1. Items 1, 2, 3 and 7 were implemented in the same edit as their tests, so their RED step was not observed. Items 4, 5, 6 have observed RED.
2. The W1, W2, W3 and W4 tests passed on first run, as with phase 7. They are regression coverage of existing behaviour, not RED.
3. `Budget::from_secs` now clamps to `MAX_TIMEOUT_SECS` instead of relying on callers.

### Review-fix gates

- `cargo fmt --all -- --check`: exit 0 (after `cargo fmt --all` on the crate)
- `cargo clippy --all-targets -- -D warnings`: exit 0
- `cargo test --workspace --locked`: exit 0 (baqueano-a2a: 30 unit, 27 lib, 18 cli)
- `scripts/release/check.sh`: exit 0 (`release check ok: 0.1.0`)
- `cargo package --workspace --locked --allow-dirty`: exit 0
- `cargo deny check`: exit 0 (advisories, bans, licenses, sources ok)
- `cargo machete`: exit 0 (no unused dependencies)
- `git diff -- Cargo.toml`: empty

### Review-fix open items

- Body-read timeouts in `fetch_card` and `rpc` still map to `Transport` (verify S2), not changed in this batch.
- Re-run `cargo package` without `--allow-dirty` after commit.
