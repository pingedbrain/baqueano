# Archive report: a2a-client

Date: 2026-11-29. Artifact store: openspec. Change folder moved to `openspec/changes/archive/2026-11-29-a2a-client`.

## Verdict

Archived. Verify verdict was PASS with WARNINGs (no CRITICAL). Phase 12 is complete. W6 (stale "three crates" wording) is resolved.

## Specs synced

| Capability | Action | Path |
|---|---|---|
| a2a-client | new main spec, copied from the change spec (no delta markers) | `openspec/specs/a2a-client/spec.md` |
| release-pipeline | MODIFIED requirement "Crate publishing" merged in place; Purpose and R-crates row reworded to every publishable workspace crate | `openspec/specs/release-pipeline/spec.md` |

## Doc updates

- `ROADMAP.md`: the v0.1 `cargo package` line now says "every publishable crate".
- `site/src/content/docs/docs/roadmap.md`: not edited. The site path is not tracked in git, so it is generated from `ROADMAP.md`.

## Design deviations

Recorded in `design.md` under "Implementation notes": no `timeout_at` wrapper, `Budget` struct over `std::time::Instant`, `--timeout` capped at 86400, relative interface URLs resolved against the agent base, first JSON-object data part.

## Tasks

Phase 12 (12.1 to 12.4) ticked. 12.4 is a maintainer action, recorded here and not automated.

## Open items carried forward

1. Maintainer: the first crates.io publish of `baqueano-a2a` needs a bootstrap `CARGO_REGISTRY_TOKEN`. After that, add a trusted publisher. Tracked in `state.yaml` rollout.
2. Verify S2 (body-read timeouts map to transport error, exit still 1) is not fixed.
3. The review-fix batch notes a re-run of `cargo package` without `--allow-dirty` after commit.
4. Nothing is committed. The working tree holds the crate, the specs, the roadmap edit and the change folder.

## Gates (from the review-fix batch, not re-run in this phase)

`cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace --locked`, `scripts/release/check.sh`, `cargo package --workspace --locked --allow-dirty`, `cargo deny check`, `cargo machete` all exit 0.
