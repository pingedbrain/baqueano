# Proposal: module-contract

## Intent

First v0.2 item: one versioned agent-module contract that runtime, client, modules and evals build on, enforced offline in CI before any runtime exists.

## Scope

### In Scope
- `docs/module-contract.md`: layout, `meta.yml`, schema rules, A2A image contract (`127.0.0.1:${A2A_PORT}`, one skill, JSON data part in, JSON artifact out, `OPENAI_BASE_URL`, `baqueano-mcp` over stdio via `BAQUEANO_LINEAGE_STORE`), `params.agent_url`.
- `contracts/module/v1alpha1/`: `meta.schema.json` (meta.yml), `io.schema.json` (module schemas: Draft 2020-12, `type: object`, `$id`), `agent-card.schema.json` (constrains `skills` only).
- `contracts/module/v1alpha1/example/`: skeleton in nf-core/modules layout (`main.nf`, `meta.yml`, `input.schema.json`, `output.schema.json`, example instances); not runnable yet.
- `scripts/modules/check.py <dir>...` + `test_check.py` (unittest, temp dirs).
- CI `test` job: tests, then `check.py` on the example and any `modules/baqueano/*`.
- ROADMAP item checked.

### Out of Scope
- `baqueano-runtime`, A2A client, `RUN_METHODS`/`QC_REVIEW`, evals, otel, provenance fields, nf-test, `nf-core modules lint`, `.nf-core.yml`.

## Capabilities

### New Capabilities
- `module-contract`: contract doc, v1alpha1 schemas, example module, offline checker.

### Modified Capabilities
- `ci-pipeline`: `test` runs the module checker and its tests (offline).

## Approach

| Decision | Choice | Reason |
|---|---|---|
| Checker | Python, `python3 -I`, unittest | matches `scripts/fixtures`, `scripts/release` |
| YAML + JSON Schema | Ubuntu `python3-yaml`, `python3-jsonschema` (apt) | stdlib has neither; no PyPI; a Rust loader waits for evals |
| Version | `v1alpha1` in path and `$id` | pre-1.0, like lineage `v1beta1` |
| Checks | meta.yml, schemas, examples; `main.nf` names `A2A_PORT`, `params.agent_url` | static |
| A2A version | neutral; card schema checks `skills[].inputModes/outputModes` only | v1.0 and v0.3 cards differ elsewhere |

## Affected Areas

| Area | Impact |
|---|---|
| `docs/module-contract.md`, `contracts/module/**` | New |
| `scripts/modules/{check,test_check}.py` | New |
| `.github/workflows/ci.yml` | Modified |
| `ROADMAP.md` | Modified |
| Rust crates | None |

## Risks

| Risk | Likelihood | Mitigation |
|---|---|---|
| A2A v1.0/v0.3 card and part shapes assumed | Med | card schema permissive outside `skills`; verify in design |
| Server start command and client location unspecified | High | design names the server command; client required on `PATH` |
| Remote agent (`agent_url`) cannot read the local store | Med | remote agent brings its own store; revisit with client |
| nf-core lint rejects extra `meta.yml` keys | Med | schemas found by file name, no new keys |
| `python3-jsonschema` missing locally | Low | clear error; CI installs it |
| ROADMAP names `nf-evals`, `nf-otel` | High | rename to `baqueano-evals`, `baqueano-otel` (separate docs PR) |

## Rollback Plan

Revert the PR; nothing depends on it yet.

## Success Criteria

- [ ] `check.py contracts/module/v1alpha1/example` exits 0; broken fixtures (missing schema, bad meta.yml, two-skill card) fail naming the file.
- [ ] CI `test` green with no Docker, network or secrets.
- [ ] The PR is at most 800 lines.
