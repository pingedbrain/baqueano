# Apply progress: module-contract

Branch `feat/module-contract` (from main). Not committed.

## TDD evidence

- Red (task 1.1): before any checker or schema existed, `python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'` ran 24 tests, all errors (`FileNotFoundError: contracts/module/v1alpha1/example`, the example and checker did not exist yet).
- Green (task 3.1): the same command runs 24 tests, all pass (`Ran 24 tests ... OK`).
- Manual (tasks 3.2, 7.2): `python3 -I scripts/modules/check.py contracts/module/v1alpha1/example` prints `ok contracts/module/v1alpha1/example`, exit 0. With `nullglob` and no `modules/` directory, `modules/baqueano/*/` expands to nothing and the result is the same, exit 0.

## Tasks

All 20 tasks in tasks.md are ticked (1.1 to 7.6). Files:

- `scripts/modules/test_check.py`, `scripts/modules/check.py`
- `contracts/module/v1alpha1/{meta,io,agent-card}.schema.json`
- `contracts/module/v1alpha1/example/{main.nf,meta.yml,input.schema.json,output.schema.json,examples/{input,output,agent-card}.json}`
- `docs/module-contract.md`
- `.github/workflows/ci.yml` (`test` job: apt install, unittest, checker with `nullglob`, `shell: bash`)
- `ROADMAP.md` line 54 ticked

## Verification run

- `cargo fmt --all -- --check`: pass
- `cargo clippy --all-targets --locked -- -D warnings`: pass (no warnings)
- `cargo test --workspace --locked`: exit 0, 142 passed, 0 failed
- Line count of new files: 716 total (budget 800)
- Private-material scan over new and modified files: no matches. (`/data/` in `ci.yml` line 125 is pre-existing, `crates/baqueano-mcp/tests/data/`.)
- `grep -n` for the five doc tokens: all present.

## Deviations and notes

1. Local Python. The sandbox has no sudo, so apt `python3-jsonschema` could not be installed. Local runs use a venv in the scratchpad (`--system-site-packages`) with a `.pth` that exposes the user-site jsonschema 4.26.0. CI installs apt jsonschema (4.10.3 on noble) as the design says. Checked with `-I`. Nothing in the repo depends on the venv.
2. Module schema `$id` values use `https://raw.githubusercontent.com/pingedbrain/baqueano/main/modules/example/v1alpha1/...`. The design leaves the exact module `$id` open, and the contract schemas keep the `contracts/module/v1alpha1/` form.
3. `io.schema.json` `$id` pattern accepts any URI scheme, as long as the string contains `v1alpha1`. This is looser than "https only" to keep the example URI form simple.
4. `main.nf` declares the port as `task.ext.a2a_port ?: 8080`, in addition to the literal `A2A_PORT` in the start command. The design did not name a `ext.a2a_port` knob, so this is an extra knob; drop it if unwanted.
5. `meta.yml` example carries `license: Apache-2.0` as the optional extra key (the allow-unknown-keys rule is tested with an appended `identifier:` key in the temp copy).
6. Not run locally: `shellcheck` (not in scope of the checker; the CI step runs it on the existing scripts only), `cargo package`, and the CI workflow itself. CI YAML parses with `yaml.safe_load`.
7. The `-I` missing-jsonschema path is covered by `test_missing_jsonschema_exits_2_without_traceback`, which hides the module through `sys.modules`.

## Open questions (carried from design)

- Port clashes on host-network engines (Apptainer).
- How a local `BAQUEANO_LINEAGE_STORE` reaches the container.
