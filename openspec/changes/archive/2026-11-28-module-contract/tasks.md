# Tasks: module-contract

Strict TDD: every implementation task is preceded by the failing-test task it must satisfy. Files are relative to the repo root. Commands run from the repo root. Nothing here touches Docker, network or secrets.

## Phase 1: Failing tests first (red)

- [x] 1.1 Create `scripts/modules/test_check.py` (unittest, stdlib only). Helper copies `contracts/module/v1alpha1/example` into `tempfile.TemporaryDirectory()`, mutates it, runs `python3 -I scripts/modules/check.py <dir>` via `subprocess` and asserts exit code and stderr naming the file. Cases: example passes (exit 0); missing `meta.yml`; missing `output.schema.json`; unparseable `meta.yml`; `meta.yml` without `name`; unknown top-level `meta.yml` key passes; schema with Draft-07 or absent `$schema`; root `"type": "array"`; missing `$id` and `$id` without `v1alpha1`; `"required": "name"` malformed schema; remote `$ref`; `examples/output.json` invalid; card with `skills: []`; card with two skills; `text/plain` mode; extra unknown card field passes; `main.nf` without `A2A_PORT`; `main.nf` without `agent_url`; two dirs with one broken (both reported, exit 1); no args exits 2 with usage; nonexistent path exits 2; hidden `jsonschema` exits 2 with no `Traceback` (run through a wrapper that sets `sys.modules['jsonschema'] = None` then `runpy.run_path`). Acceptance: `python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'` FAILS (no checker, no schemas yet). Record the red output.

## Phase 2: Contract schemas and example module

- [x] 2.1 Create `contracts/module/v1alpha1/meta.schema.json`: Draft 2020-12, `$id` contains `v1alpha1`. `required`: name, description, keywords, authors, output, tools. `keywords`: array, minItems 3, `contains`-not `"example"`. No top-level `additionalProperties: false`. Acceptance: meta-schema check passes; `meta` tests in 1.1 still red only on checker absence.
- [x] 2.2 Create `contracts/module/v1alpha1/io.schema.json`: schema for module I/O schemas. Requires `$schema` (const Draft 2020-12 URI), `$id` (pattern containing `v1alpha1`), `type` (const `object`). Acceptance: validates against itself under Draft 2020-12.
- [x] 2.3 Create `contracts/module/v1alpha1/agent-card.schema.json`: constrains only `skills` (required). `skills`: array, minItems 1, maxItems 1; each item requires `inputModes` and `outputModes`, each non-empty array of `const "application/json"` items. No other property constraints.
- [x] 2.4 Create `contracts/module/v1alpha1/example/meta.yml`: keys name, description, keywords (3+, no `example`), authors, output, tools. Plus one optional extra key to prove the allow rule.
- [x] 2.5 Create `contracts/module/v1alpha1/example/input.schema.json` and `contracts/module/v1alpha1/example/output.schema.json`: Draft 2020-12, `$id` with `v1alpha1` (absolute URI), root `type: object`, small illustrative properties.
- [x] 2.6 Create `contracts/module/v1alpha1/example/examples/input.json`, `contracts/module/v1alpha1/example/examples/output.json` (valid against 2.5), and `contracts/module/v1alpha1/example/examples/agent-card.json` (one skill, `application/json` in and out).
- [x] 2.7 Create `contracts/module/v1alpha1/example/main.nf`: static nf-core-style skeleton. Declares `A2A_PORT` (default 8080) and `task.ext.agent_url`; marked as not runnable in a comment. No `params.` reads, no nf-test, no container run.

## Phase 3: Checker (green)

- [x] 3.1 Create `scripts/modules/check.py`: imports `yaml` and `jsonschema` inside a guarded import (missing: message naming the apt package, exit 2). Implements, per the design Checker Interface: meta.yml validation, I/O schema checks (`$schema`, `$id`, root type, `check_schema`, local-`$ref` rule, validation against `io.schema.json`), example instance validation, optional `examples/agent-card.json` check, `main.nf` token check (`A2A_PORT`, `agent_url`). Reports each failure as `<file>: <message> at <json-pointer>` on stderr, `ok DIR` / `FAIL DIR` on stdout, exit 0/1/2. Output style follows `scripts/fixtures/check.py`. Acceptance: `python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'` passes fully.
- [x] 3.2 Run `python3 -I scripts/modules/check.py contracts/module/v1alpha1/example` by hand; expect exit 0 and `ok contracts/module/v1alpha1/example`. Run it with `shopt -s nullglob; python3 -I scripts/modules/check.py contracts/module/v1alpha1/example modules/baqueano/*/` in a repo without `modules/`; expect exit 0.

## Phase 4: Documentation

- [x] 4.1 Create `docs/module-contract.md`: directory layout; `meta.yml` required keys and the allow-unknown-keys rule; schema rules (Draft 2020-12, `$id` with `v1alpha1`, root object, local `$ref` only); agent-card rule; image contract (`baqueano-agent` on `PATH`, `A2A_PORT` default 8080, `127.0.0.1:${A2A_PORT}`, SIGTERM, one skill, JSON data part in, JSON artifact out, `OPENAI_BASE_URL`, `baqueano-mcp` over stdio with `BAQUEANO_LINEAGE_STORE`, `baqueano-a2a` client with `send --agent URL --input FILE --output FILE [--timeout SECS=60]`); `params.agent_url` mapping snippet (`withName`/`ext.agent_url = params.agent_url`); exit codes of `check.py`; versioning rule. English only; no `nf-agents`, no host paths, no private names. Acceptance: `grep -n -i 'A2A_PORT\|OPENAI_BASE_URL\|BAQUEANO_LINEAGE_STORE\|ext.agent_url\|baqueano-agent' docs/module-contract.md` matches all five; `grep -rn 'nf-agents' docs/module-contract.md contracts scripts/modules` is empty.

## Phase 5: CI wiring

- [x] 5.1 Modify `.github/workflows/ci.yml`, job `test`, after the release checks: step `sudo apt-get update && sudo apt-get install -y --no-install-recommends python3-jsonschema python3-yaml`; step `python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'`; step `shopt -s nullglob; python3 -I scripts/modules/check.py contracts/module/v1alpha1/example modules/baqueano/*/` (bash shell, `nullglob` set). No `secrets.`, no `docker`, no `cargo publish`. Acceptance: YAML parses (`python3 -c 'import yaml'` is not available on all runners, so use `python3 -I -c "import yaml,sys; yaml.safe_load(open('.github/workflows/ci.yml'))"` locally) and `grep -n 'secrets\.\|docker' .github/workflows/ci.yml` shows no new match.

## Phase 6: Roadmap

- [x] 6.1 Modify `ROADMAP.md` line 54: change `- [ ] Module contract:` to `- [x] Module contract:`. Change nothing else (the `nf-evals`/`nf-otel` rename is a separate docs PR). Acceptance: `grep -c '\[x\] Module contract' ROADMAP.md` prints 1.

## Phase 7: Final verification

- [x] 7.1 `python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'` passes offline.
- [x] 7.2 `python3 -I scripts/modules/check.py contracts/module/v1alpha1/example` exits 0.
- [x] 7.3 `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace` pass (no Rust files changed; confirms no regression).
- [x] 7.4 `git status --short` shows only the files listed in the design File Changes plus `ROADMAP.md`, `.github/workflows/ci.yml` and this change directory.
- [x] 7.5 Size: `cat` of all new and modified files under the change stays at or below 800 lines (proposal success criterion).
- [x] 7.6 Private-material scan over new/modified files: no private names, host paths or `nf-agents` naming.
