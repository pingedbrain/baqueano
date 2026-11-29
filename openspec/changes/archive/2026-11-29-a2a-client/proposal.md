# Proposal: A2A client (`baqueano-a2a`)

## Intent

The module contract requires `baqueano-a2a` on `PATH` in module images; ROADMAP v0.2 requires it to negotiate A2A v1.0 or v0.3 from the card. It does not exist yet.

## Scope

### In Scope
- New crate `crates/baqueano-a2a`: lib (hand-rolled serde wire types for v1.0 and v0.3, card negotiation, client, `thiserror` errors) and bin `baqueano-a2a`.
- CLI: `baqueano-a2a send --agent URL --input FILE --output FILE [--timeout SECS=60]`.
- Flow: poll `URL/.well-known/agent-card.json` until HTTP 200; pick a JSON-RPC interface, v1.0 preferred over v0.3; send one message with one JSON data part; poll `GetTask` / `tasks/get` until a terminal state; write the first artifact's JSON data to `--output`.
- Non-zero exit with a clear message on timeout, unsuccessful task, no JSON artifact, no supported interface, bad input, HTTP or JSON-RPC error.
- Full crates.io metadata at the shared workspace version; passes `scripts/release/check.sh`.
- Tests: wire-type unit tests; in-process axum mock servers (v1.0, v0.3) on `127.0.0.1:0`; bin tests via `CARGO_BIN_EXE_baqueano-a2a`.

### Out of Scope
- HTTP+JSON and gRPC bindings, streaming, auth.
- `baqueano-runtime`, serving, the `/v03` card layout (own change).
- `taskId`/`contextId` provenance output (later v0.2 item).
- Docker image; runtime images install the binary later.

## Capabilities

### New Capabilities
- `a2a-client`: CLI contract, card negotiation, send/poll flow, output, exit codes, timeout.

### Modified Capabilities
- `release-pipeline`: "Three crates published" becomes every workspace crate, `baqueano-a2a` included.

## Approach

Hand-rolled types over workspace `reqwest`. No A2A SDK: the official one is v1-only (v0.3 is hand-written anyway) and widens the cargo-deny surface. No new workspace dependencies. One deadline from `--timeout` covers card polling, send and task polling.

## Affected Areas

| Area | Impact | Description |
|------|--------|-------------|
| `crates/baqueano-a2a/` | New | lib, bin, README, tests |
| `Cargo.lock` | Modified | new member |
| `openspec/specs/release-pipeline/spec.md` | Modified | crate count scenario |
| `ROADMAP.md` | Modified | tick client item when done |

## Risks

| Risk | Likelihood | Mitigation |
|------|------------|------------|
| v0.3 wire shapes (`kind`, `blocking`) differ from real servers | Med | Check fixtures against the v0.3 JSON schema / sample before merge |
| v1 JSON-RPC `params` names unverified | Med | Check against `a2a-lf` source during design |
| Trusted Publishing cannot create a new crate | High | Maintainer publishes the first `baqueano-a2a` release with a bootstrap token |
| Mocks drift from real runtimes | Low | Runtime change reuses the fixtures |

## Rollback Plan

Revert the PR(s); the crate has no dependents. If published, `cargo yank` it.

## Dependencies

- None in code. First crates.io publish needs a maintainer token.

## Success Criteria

- [ ] Bin round trip passes against both a v1.0 and a v0.3 mock server in CI, including a non-terminal-then-completed task.
- [ ] Failure cases (timeout, failed task, no JSON artifact, unsupported card) exit non-zero with a message.
- [ ] CI lint, test, deny, machete and `scripts/release/check.sh` pass.
- [ ] `cargo package -p baqueano-a2a --list` contains no `tests/` paths.
