# Archive Report: module-contract

**Date**: 2026-11-28
**Artifact store**: openspec
**Verdict at archive**: PASS WITH WARNINGS (verify-report.md: 0 CRITICAL; tasks 19/19 complete)

## Evidence

- verify-report.md: unit tests 24/24 (jsonschema 4.10.3, PyYAML 6.0.1), example module check exits 0, nullglob run over `modules/baqueano/*` exits 0, `ci.yml` parses, `cargo fmt`, `cargo clippy -D warnings` and `cargo test --workspace --locked` pass.
- Post-verify changes by the orchestrator, not re-verified by archive:
  - example module moved to `contracts/module/v1alpha1/example/` (schema `$id`s now point at real paths; resolves verify WARNING 1);
  - `task.ext.a2a_port` documented in `docs/module-contract.md` (resolves verify SUGGESTION 3).
  - Tests still 24/24 with jsonschema 4.10.3 per orchestrator.
- No commit, push or PR performed.

## Specs synced to openspec/specs/

| Domain | Action | Details |
|--------|--------|---------|
| module-contract | Created (new capability) | Copied from the change (no prior main spec); 11 requirements |
| ci-pipeline | Updated | MODIFIED `Test job` replaced in place: adds module checks (M-unit, M-example, M-modules), apt Python deps, and module no-secret/no-Docker scenarios. All other requirements untouched. |

Main specs contain no delta markers (MODIFIED/ADDED/REMOVED/RENAMED).

## Carried-forward items (from verify-report.md)

- Open verify WARNINGS: 2 (no test for missing-`yaml` exit-2 path), 3 (`actionlint`/`shellcheck` not run locally), 4 (static-only requirements M-doc, version-in-`$id`, no-network, git-status-unchanged have no automated test).
- Open verify SUGGESTIONS: 2 (missing-`yaml` test, mirroring jsonschema) and 3 (`test_contract_ids_contain_v1alpha1`).
- Module `$id` path (verify WARNING 1) is resolved by the post-verify move; the `$id` host/owner segment is unchanged.

## SDD Cycle Complete

Proposal, specs, design, tasks, apply, and verify are complete. Change archived; main specs updated.
