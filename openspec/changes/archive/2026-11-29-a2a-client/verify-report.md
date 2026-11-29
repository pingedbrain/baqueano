# Verify report: a2a-client

Date: 2026-11-29. Mode: strict TDD (`cargo test -p baqueano-a2a --locked`; workspace `cargo test --workspace --locked`). Branch feat/a2a-client, uncommitted.

## Verdict

**PASS with WARNINGs.** No CRITICAL issues. All gates green. Remaining items are test coverage gaps against spec scenarios, one private-material wording issue in committed-to-be artifacts, and pending archive tasks.

## Gates

| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| `cargo test --workspace --locked` | exit 0 (baqueano-a2a: 28 unit, 19 lib, 12 cli; all other crates pass) |
| `scripts/release/check.sh` | exit 0, `release check ok: 0.1.0` |
| `cargo package --workspace --locked --allow-dirty` | exit 0 |
| `cargo package -p baqueano-a2a --list` | no `tests/` path (Cargo.toml, Cargo.lock, README.md, src/{card,http,lib,main,wire}.rs) |
| `cargo deny check` | exit 0 |
| `cargo machete` | exit 0 |

No CRITICAL fixes were needed, so no code was changed during verify.

## Static checks (non-test src)

- No `unwrap(`, `expect(`, `panic!`, or indexing on external data. All occurrences are inside `#[cfg(test)]` blocks.
- No `println!`. The single `eprintln!` (`main.rs`) prints only the `Error` Display text.
- Error Display strings carry no headers or bodies. `Transport` and `Http` URLs go through `without_url()` or `redact()`. Status and state text are bounded to 200 chars.

## Wire-shape spot check

Compared `wire.rs`, `card.rs`, `lib.rs::send_params`, `http.rs::rpc`, and the mocks in `tests/common/mod.rs` against design.md "Wire examples":

- v1.0: `SendMessage` and `GetTask`; `ROLE_USER` and `ROLE_AGENT`; data part `{data, mediaType:"application/json"}`; `TASK_STATE_*` names; `A2A-Version: 1.0` header; no `configuration`; send result wrapped as `{task}` or `{message}`; GetTask result is a bare task. Matches.
- v0.3: `message/send` and `tasks/get`; `kind` on message, part and task; `role:"user"`; `configuration:{blocking:true}`; no `A2A-Version` header; kebab-case states. Matches.
- Negotiation: v1 entry preferred; v0.3 entry inside a v1 card; top-level v0.3 card with defaults. Matches design rules 1 to 4.

Caveat: the mocks were written from the same design understanding, so they check internal consistency, not the external reference. The raw sources were not re-fetched in this pass.

## Spec compliance matrix (`specs/a2a-client/spec.md`)

| Requirement / scenario | Test(s) | Status |
|---|---|---|
| CLI usage: missing options (A-cli) | cli `missing_output_names_it_and_exits_2`; no-arg `no_arguments_is_usage_error` | covered |
| CLI: invalid timeout | cli `invalid_timeout_names_timeout` | covered |
| CLI: non-HTTP agent URL | cli `non_http_agent_names_agent` | covered |
| Input: not an object sends nothing | cli `input_that_is_not_an_object_sends_nothing` | covered |
| Input: file missing | cli `missing_input_file_exits_2` | covered |
| Input: unreadable or invalid JSON | none | **WARNING W3** |
| Card: 503 then 200 (A-rt-v1) | lib `card_503_then_200` | covered |
| Card: never ready, names timeout and URL (A-fail) | lib `card_never_ready_names_timeout_and_url` | covered |
| Card: body not a card, no retry | lib `card_body_that_is_not_a_card_fails_at_once` | covered |
| Negotiation: v1 preferred | unit `both_present_v1_wins`; lib round trip | covered |
| Negotiation: v0.3 fallback (A-rt-v03) | lib `round_trip_v03`; unit `v03_top_level_url_negotiates_v03` | covered |
| Negotiation: gRPC/HTTP+JSON only, no request | lib `grpc_only_card_sends_nothing`; unit `grpc_and_http_json_only_is_no_interface_listing_pairs` | covered |
| Send: one message with input (A-rt-v1) | lib `round_trip_v1` (asserts payload, one send, `A2A-Version`) | covered |
| Send: exactly one send (A-rt-v03) | lib `round_trip_v03` | covered |
| Poll: working then completed | lib `round_trip_v1`, `round_trip_v03`; cli round trips | covered |
| Message with JSON data part, no poll (A-msg) | lib `message_with_data_part_no_poll`; cli `message_reply_with_data_part_exits_0` | covered |
| Message without JSON data part: exit 1, no output (A-msg) | unit `text_only_message_is_no_artifact` only | **WARNING W1** |
| Failed task names state and text (A-fail) | lib `failed_task_names_state_and_text` | covered |
| input-required / auth-required not polled | lib `input_required_and_auth_required_are_not_polled` | covered |
| canceled / rejected exit 1 | unit state map only | **WARNING W4** |
| UNSPECIFIED is protocol error | lib `unspecified_state_is_protocol_error` | covered |
| Output: artifact written, no temp file left | cli `round_trip_*` (leftover check) | covered |
| Output: no data part, no output file | lib `completed_with_text_only_artifacts_is_no_artifact` | covered |
| Output: write fails, exit 1, no partial file | cli `missing_output_directory_exits_1_and_writes_nothing` | covered |
| JSON-RPC error with code and text | lib `json_rpc_error_carries_code_and_message` | covered |
| Mismatched id | lib `mismatched_id_is_protocol_error` | covered |
| HTTP 500 names status | lib `http_500_names_the_status` | covered |
| -32009 unsupported version | lib `code_32009_is_version_not_supported` | covered |
| HTML 200 rejected by content type | lib `html_200_is_rejected_by_content_type` | covered |
| Non-JSON body with JSON content type | none (`envelope` unit tests cover shape, not invalid bytes) | **WARNING W3b** |
| Oversized body, bounded read | lib `oversized_body_is_too_large`; unit `oversized_body_stops_after_limit_plus_one_chunk` | covered |
| Overall deadline: hang (A-fail) | lib `hang_hits_the_deadline`; cli `timeout_one_second_ends_about_then` | covered |
| Overall deadline: working forever | lib `working_forever_hits_the_deadline` | covered |
| Overall deadline spans card and send | none (card is ready immediately in the hang test) | **WARNING W2** |
| Exit codes 0 / 1 / 2 | cli tests | covered |
| Credentials: userinfo not printed (A-cli) | cli `credentials_in_agent_url_are_not_printed`; unit `redact_drops_userinfo_and_query` | covered |
| Round trip in CI, both versions | lib `round_trip_v1`, `round_trip_v03` | covered |

Release-pipeline delta (`specs/release-pipeline/spec.md`):

| Requirement / scenario | Evidence | Status |
|---|---|---|
| Crates job: env `release`, trusted publishing, token fallback only if set | `.github/workflows/release.yml` lines 31-60 (committed) | satisfied |
| `cargo publish --workspace` publishes all members | release.yml line 60 | satisfied |
| check.sh covers every publishable member | `scripts/release/check.sh` is generic over members; output `0.1.0` | satisfied |
| R-crates: four crates at `0.1.0` on a real tag | needs a `v0.1.0` tag | pending (release) |
| New crate bootstrap with `CARGO_REGISTRY_TOKEN` | maintainer action (state.yaml rollout, tasks 12.4) | pending (maintainer) |
| Main spec still says "three crates" | `ROADMAP.md:46`, `site/.../roadmap.md:49`, `openspec/specs/release-pipeline/spec.md:5,16,72-74` | **WARNING W6**, archive tasks 12.1 and 12.2 |

## Findings

### CRITICAL

None.

### WARNING

- **W1. A-msg negative case has no integration test.** A message reply without a JSON-object data part must exit 1 with "no JSON artifact" and leave `--output` absent. Only the unit test `text_only_message_is_no_artifact` covers the parser. Add a lib or cli test with a text-only message.
- **W2. "Overall deadline spans card and send" is untested.** Add a mock whose card becomes ready after about 1 s, with a send that hangs and `--timeout 2`. Assert elapsed is about 2 s, not about 3 s.
- **W3. Input-file error paths are partly untested.** Invalid JSON and an unreadable file (for example a directory) should exit 2 and name the file. Also add a non-JSON body with a JSON content type, which should exit 1.
- **W4. canceled and rejected exit paths lack an integration test.** Their state mapping is unit-tested only. Add one parameterised test over canceled, rejected, and input-required.
- **W6. Stale "three crates" wording.** Covered by archive tasks 12.1 and 12.2. Not a verify defect, but note it before archive.
- **W7. Private-material wording in openspec artifacts.** `apply-progress.md` line 49 contains a scratch-directory file URL. `tasks.md` lines 97-98 contain home and data path prefixes as grep patterns. These are in the change folder, which will be committed. Reword them, or confirm the change folder is not committed. Crate sources and the README are clean.

### SUGGESTION

- **S1. Design deviations, documented only in apply-progress.** There is no `timeout_at` wrapper; the deadline is enforced by per-request timeouts plus loop checks. The public signature takes `Budget`, not an `Instant`. `std::time::Instant` is used instead of `tokio::time::Instant`. Behaviour meets the spec. Record these in design.md when archiving.
- **S2. Body-read timeouts map to a generic error.** In `fetch_card` and `rpc`, a reqwest timeout during `read_bounded` becomes `Error::Transport` ("request failed") instead of `Error::Timeout`. Exit is still 1. Map `is_timeout()` to `budget.timed_out()`.
- **S3. `grpc_only_card_sends_nothing` asserts only the variant.** The listing is covered by the unit test, so this is cosmetic.

## Risks

- The mocks and the implementation share one reading of the design. The reference v0.3 sample and the v1.0 proto were fetched during design, not re-fetched here. Run one interop check against a real v1.0 or v0.3 server before the first release.
- The first crates.io publish needs the maintainer's bootstrap token and a trusted-publisher setup (state.yaml rollout).
- `Cargo.lock` has reordered existing entries (no version changes). Review before commit.

## Next

Address W1 to W4 (test additions), W7 (wording), then archive phase (tasks 12.1 to 12.4). Changes are uncommitted; `cargo package` was run with `--allow-dirty`, so re-run without it after commit.
