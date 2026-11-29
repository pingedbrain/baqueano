# Verify report: module-contract

Status: pass with warnings. No CRITICAL findings. No code changed by verify.

## Checks run

| # | Check | Result |
|---|---|---|
| 1 | Unit tests, CI pins (jsonschema 4.10.3, PyYAML 6.0.1), `python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'` | PASS, 24/24 |
| 1 | `python3 -I scripts/modules/check.py contracts/module/v1alpha1/example` | PASS, exit 0, `ok contracts/module/v1alpha1/example` |
| 1 | Same with `shopt -s nullglob` and `modules/baqueano/*/` (no `modules/` dir) | PASS, exit 0 |
| 3 | `.github/workflows/ci.yml` parses with `yaml.safe_load`; jobs: lint, test, contract, integration, docker | PASS |
| 3 | `test` job contains apt install, unittest step, checker step with `shell: bash` and `shopt -s nullglob` | PASS |
| 3 | `actionlint`, `shellcheck` | Not installed locally; not run |
| 5 | `cargo fmt --all -- --check` | PASS |
| 5 | `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| 5 | `cargo test --workspace --locked` | PASS, all suites ok |
| 6 | Private-material and `nf-agents` grep over `docs/module-contract.md contracts scripts/modules ci.yml ROADMAP.md` | No matches for `nf-agents`, paths, or private names. Only `pingedbrain` (origin remote owner) appears in `$id` and `homepage` URLs |

Note on install: the default pip index returned a 401 (CodeArtifact credentials). The pinned wheels were installed with `pip install --isolated --index-url https://pypi.org/simple`. Venv: `/tmp/claude-1000/-data-home-Descargas/37377b8f-9261-49c4-bd1f-ad4eb7305290/scratchpad/venv410`.

## Spec compliance (2)

module-contract spec:

| Requirement | Coverage | Gap |
|---|---|---|
| Module directory layout | `test_missing_meta_yml_fails`, `test_missing_output_schema_fails`, `test_missing_example_output_fails`, `test_example_passes` | none |
| meta.yml validity | `test_unparseable_meta_yml_fails`, `test_meta_without_name_fails`, `test_unknown_meta_key_passes` | none |
| I/O schemas Draft 2020-12 | `test_schema_not_draft_2020_fails`, `test_root_not_object_fails`, `test_missing_or_wrong_id_fails`, `test_malformed_schema_fails`, `test_remote_ref_fails` | none |
| Example instances validate | `test_invalid_example_output_fails` | none |
| Agent card skills | `test_card_with_one_skill_passes`, `..._zero_skills_fails`, `..._two_skills_fails`, `..._text_plain_mode_fails`, `..._extra_field_passes` | none |
| Image contract in main.nf | `test_main_nf_without_a2a_port_fails`, `test_main_nf_without_agent_url_fails` | M-doc is static only; verified by grep (7 token matches, `params.agent_url` mapping present in docs line 98) |
| Example is static skeleton | Checked, not run; no Nextflow or container step in CI | none |
| Checker invocation, multiple dirs | `test_two_dirs_one_broken_reports_both` | "all valid" and empty-glob cases verified by hand, not by test |
| Exit codes | `test_no_arguments_exits_2_with_usage`, `test_nonexistent_path_exits_2`, `test_missing_jsonschema_exits_2_without_traceback` | Missing `yaml` (exit 2) not tested, only `jsonschema` |
| Offline and dependency-light | Tests use temp dirs; checker imports only yaml and jsonschema | "git status unchanged" and "no network" not asserted by a test |
| Versioning | `$id` contains `v1alpha1` on all schemas (static, verified by grep) | no test |

ci-pipeline spec:

| Requirement | Coverage | Gap |
|---|---|---|
| Module checks in `test` after apt install, in the order required | `ci.yml` lines 53-57 | none |
| M-unit, M-example, M-modules scenarios | Unit tests and manual checker runs above | M-modules "failing baqueano module" scenario not testable until a module exists |
| No secrets, no docker, no `cargo publish` in the module steps | grep of `ci.yml` (`secrets.` and `docker` only in pre-existing lines) | none |

## Deviation review (4)

1. Module `$id` `https://raw.githubusercontent.com/pingedbrain/baqueano/main/modules/example/v1alpha1/...`. **Keep**, with a WARNING. The URL points at a path that does not exist in the repo; the example lives in `contracts/module/v1alpha1/example`. It is never fetched, and the spec only requires `v1alpha1` in the `$id`. A future `modules/baqueano/*` path would need a matching `$id`.
2. `io.schema.json` `$id` pattern `^[a-zA-Z][a-zA-Z0-9+.-]*:.*v1alpha1`. **Keep.** The spec says "contains `v1alpha1`", and this matches that wording. It is looser than the design's "absolute URI", but still an absolute URI.
3. `task.ext.a2a_port` knob in `main.nf`. **Keep.** The design's port row says "can be overridden", so an override is in scope. It is one line. SUGGESTION: document it in `docs/module-contract.md` so it is not an undocumented knob.
4. `license: Apache-2.0` in `meta.yml`. **Keep.** Task 2.4 asks for one optional extra key to prove the allow-unknown-keys rule. It is a real nf-core key, not a new contract key.

## Ponytail

- `task.ext.a2a_port` is the only extra knob (see 3).
- No unrequested abstractions in the checker. Single module, single class, no config.

## Findings

### CRITICAL

None.

### WARNING

1. Module `$id` points at `modules/example/v1alpha1/` which does not exist in the repo (deviation 1). Fix before the first real `modules/baqueano/*` module lands.
2. Unit tests do not cover the missing-`yaml` exit-2 path (spec "Missing dependency" covers both packages).
3. `shellcheck` and `actionlint` were not run (not installed). The CI step `shellcheck demo/run.sh scripts/release/check.sh` does not include the module steps, so no shell is added beyond the `shopt` line.
4. Static-only requirements (M-doc, version in `$id`, no-network, git-status-unchanged) have no automated test.

### SUGGESTION

1. Document `task.ext.a2a_port` in `docs/module-contract.md`.
2. Add a test for missing `yaml` (exit 2, no traceback), mirroring the jsonschema test.
3. Add a `test_contract_ids_contain_v1alpha1` case to lock the version rule.

## Verdict

Ready to archive. All required checks pass with CI-pinned dependencies, and the spec scenarios map to tests or to static checks that were run by hand.
