# ci-pipeline Specification (delta)

## MODIFIED Requirements

### Requirement: Test job

Job `test` MUST run `cargo test --workspace --locked`, the offline fixture checks (C-fixtures), the demo checks (C-demo-unit: tour unittest and `shellcheck demo/run.sh`), the release metadata check `scripts/release/check.sh` (R-check), the module contract checks (M-unit, M-example, M-modules) and `cargo package --workspace --locked` (R-pkg). It MUST fail if any of them fails. The fixture, demo and module checks MUST NOT need Docker or network. The packaging step needs only the crates.io index, as the `contract` job does. Neither the release check nor the packaging step publishes anything.

The module checks MUST run after the Python dependencies `python3-yaml` and `python3-jsonschema` are installed from apt on the runner. They MUST run `python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'`, then `python3 -I scripts/modules/check.py contracts/module/v1alpha1/example`, then `python3 -I scripts/modules/check.py modules/baqueano/*`.

#### Scenario: Failing test (C-run, V-yaml)
- GIVEN a failing test in any member
- WHEN `test` runs
- THEN the job fails

#### Scenario: Corrupted fixture (C-fixtures)
- GIVEN a PR that changes one byte of a data file under `fixtures/lineage/`
- WHEN `test` runs
- THEN the job fails naming the file

#### Scenario: Broken tour logic (C-demo-unit)
- GIVEN a PR that makes `tour.py` accept a diff with extra changes
- WHEN `test` runs
- THEN `TourTests.test_unexpected_diff_fails` fails the job

#### Scenario: Missing crate keyword (R-check)
- GIVEN a PR that removes `keywords` from a publishable crate
- WHEN `test` runs
- THEN `scripts/release/check.sh` fails the job naming the crate

#### Scenario: Unpackageable crate (R-pkg)
- GIVEN a PR that makes a crate depend on an unpublished path-only crate without a version
- WHEN `test` runs
- THEN `cargo package --workspace --locked` fails the job

#### Scenario: Module unit tests fail (M-unit)
- GIVEN a PR that breaks `scripts/modules/check.py` so a fixture no longer fails
- WHEN `test` runs
- THEN the job fails at the module unit-test step

#### Scenario: Example module invalid (M-example)
- GIVEN a PR that removes `contracts/module/v1alpha1/example/output.schema.json`
- WHEN `test` runs
- THEN `check.py contracts/module/v1alpha1/example` exits 1 and the job fails naming the file

#### Scenario: Baqueano module invalid (M-modules)
- GIVEN a PR that adds `modules/baqueano/foo/` whose `meta.yml` fails the schema
- WHEN `test` runs
- THEN the job fails naming `modules/baqueano/foo/meta.yml`

#### Scenario: No baqueano modules yet (M-modules)
- GIVEN no directory matches `modules/baqueano/*`
- WHEN `test` runs
- THEN the module step does not fail on that alone (decided: the CI step runs under `nullglob`; see module-contract Requirement "Checker invocation")

#### Scenario: No publish from CI (V-yaml)
- GIVEN `ci.yml`
- THEN it contains no `cargo publish`, no `CARGO_REGISTRY_TOKEN` and no `secrets.` reference

#### Scenario: Module checks need no secrets or Docker (V-yaml)
- GIVEN `ci.yml`
- THEN the module steps use no `secrets.*` and no `docker` command
