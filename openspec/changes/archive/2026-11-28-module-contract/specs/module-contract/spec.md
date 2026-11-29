# module-contract Specification

## Purpose

The versioned agent-module contract: the layout of a baqueano module directory (nf-core `modules` shape), the `meta.yml` and module I/O schema rules, the A2A agent-card constraint, the image contract an agent module must honour, and the offline checker `scripts/modules/check.py` that enforces them in CI. Contract version: `v1alpha1`. Nothing here runs a module; the example module is a static skeleton.

## Verification checks

| ID | Kind | Command / name |
|----|------|----------------|
| M-unit | test (offline) | `python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'` passes |
| M-example | test (offline) | `python3 -I scripts/modules/check.py contracts/module/v1alpha1/example` exits 0 |
| M-modules | test (offline) | `python3 -I scripts/modules/check.py modules/baqueano/*` exits 0 (vacuously when no module exists, see Requirement "Checker invocation") |
| M-broken | test (offline) | unit fixtures in `test_check.py`: missing schema, bad `meta.yml`, two-skill card each make the checker exit non-zero and name the file |
| M-doc | verify (static) | `docs/module-contract.md` lists the layout, `meta.yml`, schema rules, image contract and the `agent_url` mapping of this spec |
| M-deps | verify (static) | the checker imports only the stdlib, `yaml` and `jsonschema`; missing modules produce a clear error (exit 2) |

## Requirements

### Requirement: Module directory layout

A module directory MUST contain `main.nf`, `meta.yml`, `input.schema.json` and `output.schema.json`, and MUST contain `examples/input.json` and `examples/output.json`. The checker MUST treat each directory passed on the command line as one module.

#### Scenario: Complete layout passes (M-example)
- GIVEN `contracts/module/v1alpha1/example` with all required files
- WHEN `check.py contracts/module/v1alpha1/example` runs
- THEN it exits 0

#### Scenario: Missing meta.yml (M-broken)
- GIVEN a module directory without `meta.yml`
- WHEN `check.py` runs on it
- THEN it exits non-zero and the message names the directory and `meta.yml`

#### Scenario: Missing schema file (M-broken)
- GIVEN a module directory without `output.schema.json`
- WHEN `check.py` runs on it
- THEN it exits non-zero and the message names `output.schema.json`

### Requirement: meta.yml validity

`meta.yml` MUST parse as YAML and MUST validate against `contracts/module/v1alpha1/meta.schema.json`. The schema MUST be found by file name. The required keys are `name`, `description`, `keywords` (at least 3 entries, none equal to `example`), `authors`, `output` and `tools`. Unknown keys MUST be allowed: the schema MUST NOT set `additionalProperties: false` at top level, because nf-core `meta.yml` carries optional keys.

#### Scenario: Valid meta.yml (M-example)
- GIVEN a `meta.yml` that matches the schema
- THEN the checker reports no error for it

#### Scenario: Unparseable meta.yml (M-broken)
- GIVEN a `meta.yml` that is not valid YAML
- THEN the checker exits non-zero and names the file

#### Scenario: Schema violation (M-broken)
- GIVEN a `meta.yml` missing a required key (e.g. `name`)
- THEN the checker exits non-zero, names the file and the missing key

#### Scenario: Unknown top-level key is allowed
- GIVEN a `meta.yml` with an extra top-level key that is not in the required set (e.g. `identifier`)
- THEN the checker reports no error for it

### Requirement: Module I/O schemas use Draft 2020-12

`input.schema.json` and `output.schema.json` MUST declare `"$schema": "https://json-schema.org/draft/2020-12/schema"`, MUST declare an `$id` that contains `v1alpha1`, and MUST have `"type": "object"` at the root. Each MUST validate against `contracts/module/v1alpha1/io.schema.json` and MUST pass jsonschema's `check_schema` for Draft 2020-12. Their `$ref` values MUST be local (start with `#`); remote references are rejected, because the checker runs offline.

#### Scenario: Valid schemas pass (M-example)
- GIVEN the example module's two schema files
- THEN the checker reports no error for them

#### Scenario: Not Draft 2020-12 (M-broken)
- GIVEN a schema whose `$schema` is Draft-07 or absent
- THEN the checker exits non-zero and names the file

#### Scenario: Root not an object (M-broken)
- GIVEN a schema with `"type": "array"` at the root
- THEN the checker exits non-zero and names the file

#### Scenario: Missing or wrong $id (M-broken)
- GIVEN a schema with no `$id`, or one that does not contain `v1alpha1`
- THEN the checker exits non-zero and names the file

#### Scenario: Schema is itself invalid (M-broken)
- GIVEN a schema with a malformed keyword value (e.g. `"required": "name"`)
- THEN the checker exits non-zero and names the file, using the jsonschema meta-validation error

#### Scenario: Remote $ref rejected (M-broken)
- GIVEN a schema containing `"$ref": "https://example.com/x.json"`
- THEN the checker exits non-zero and names the file

### Requirement: Example instances validate

`examples/input.json` and `examples/output.json` MUST be present and MUST validate against the module's `input.schema.json` and `output.schema.json` respectively. `examples/agent-card.json` is optional; when present it MUST satisfy the agent-card constraint below.

#### Scenario: Example instance invalid (M-broken)
- GIVEN `examples/output.json` that does not match `output.schema.json`
- THEN the checker exits non-zero and names `examples/output.json`

### Requirement: Agent card skills constraint

`agent-card.schema.json` MUST constrain only `skills`: `skills` MUST be an array of exactly one item. Each skill MUST declare `inputModes` and `outputModes` as non-empty arrays, and every entry in them MUST be `application/json` (any other media type, including `text/plain`, is a failure). The schema MUST NOT constrain any other card field, so that A2A v1.0 and v0.3 cards both validate when they otherwise conform.

The checker MUST read the card from `examples/agent-card.json` in the module directory (decided; see design Checker Interface).

#### Scenario: One skill passes (M-example)
- GIVEN a card with one skill declaring `application/json` in and out
- THEN the card validates

#### Scenario: Zero skills (M-broken)
- GIVEN a card with `skills: []`
- THEN the checker exits non-zero and the message names the card file

#### Scenario: Two skills (M-broken)
- GIVEN a card with two skills
- THEN the checker exits non-zero and the message names the card file and the count

#### Scenario: Non-JSON mode (M-broken)
- GIVEN a skill whose `inputModes` or `outputModes` contains `text/plain`
- THEN the checker exits non-zero and names the card file and the mode

#### Scenario: Other card fields unconstrained
- GIVEN a card with an extra, unknown top-level field and otherwise valid `skills`
- THEN the card validates (the schema is permissive outside `skills`)

### Requirement: Image contract in main.nf

`main.nf` MUST reference the A2A port variable `A2A_PORT` and the task extension `task.ext.agent_url`. The pipeline-level knob stays `params.agent_url`: the module MUST NOT read `params` directly. The mapping `ext.agent_url = params.agent_url` is documented in `docs/module-contract.md` as the snippet a pipeline puts in its `modules.config`. The checker enforces only the static token references (`A2A_PORT` and `agent_url`); runtime behaviour is out of scope.

`docs/module-contract.md` MUST define the image contract: the image starts `baqueano-agent` on `PATH` with no arguments; the agent reads `A2A_PORT` (default `8080`), binds `127.0.0.1:${A2A_PORT}`, stops on SIGTERM, accepts one skill with a JSON data part as input and returns a JSON artifact as output, reads `OPENAI_BASE_URL`, and spawns `baqueano-mcp` over stdio with `BAQUEANO_LINEAGE_STORE` set. The image also carries `baqueano-a2a` on `PATH` as the client.

#### Scenario: Required references present (M-example)
- GIVEN `contracts/module/v1alpha1/example/main.nf`
- THEN the checker finds `A2A_PORT` and `agent_url` and reports no error

#### Scenario: Missing A2A_PORT (M-broken)
- GIVEN a `main.nf` that never mentions `A2A_PORT`
- THEN the checker exits non-zero and names `main.nf`

#### Scenario: Missing agent_url (M-broken)
- GIVEN a `main.nf` that never mentions `agent_url`
- THEN the checker exits non-zero and names `main.nf`

#### Scenario: Image contract documented (M-doc)
- GIVEN `docs/module-contract.md`
- THEN it states the `baqueano-agent` start command, the port, the skill, JSON in/out, `OPENAI_BASE_URL`, `BAQUEANO_LINEAGE_STORE`, and the `params.agent_url` to `ext.agent_url` mapping

### Requirement: Example module is a static skeleton

`contracts/module/v1alpha1/example/` MUST be a skeleton in nf-core/modules layout that is not runnable. It MUST NOT be executed by any test, and the CI check on it MUST need no Docker, network or secrets.

#### Scenario: Checked, not run (M-example)
- GIVEN the CI `test` job
- THEN `check.py` runs on the example and no Nextflow or container step runs for it

### Requirement: Checker invocation and multiple directories

`check.py` MUST accept one or more module directories as positional arguments. It MUST check every given directory, report every failure (not only the first), and exit non-zero if any directory fails. The checker MUST be run with `python3 -I`.

#### Scenario: Multiple directories, one broken (M-unit)
- GIVEN two directories, one valid and one missing `main.nf`
- WHEN `check.py` runs on both
- THEN it reports the failure for the second, still checks the first, and exits non-zero

#### Scenario: All valid (M-example)
- GIVEN several valid module directories
- THEN the checker exits 0

#### Scenario: Glob matching nothing (decided)
- GIVEN `modules/baqueano/*` matches no directory
- THEN the CI step does not fail on that alone: the CI step runs under `shopt -s nullglob`, so the glob expands to nothing and only the example is checked

### Requirement: Exit codes

`check.py` MUST exit `0` when all directories pass, `1` when at least one contract check fails, and `2` on usage or environment errors (no directory argument, a path that is not a directory, a missing Python dependency, an unloadable contract schema). Usage and environment errors MUST print a message to stderr naming the problem; they MUST NOT print a traceback.

#### Scenario: Success (M-example)
- GIVEN valid input
- THEN exit code is 0

#### Scenario: Contract failure (M-broken)
- GIVEN a module with a bad `meta.yml`
- THEN exit code is 1

#### Scenario: No arguments
- GIVEN `check.py` run with no directory
- THEN it prints usage to stderr and exits 2

#### Scenario: Not a directory
- GIVEN a path that does not exist
- THEN it exits 2 and names the path

#### Scenario: Missing dependency
- GIVEN `python3-yaml` or `python3-jsonschema` is not installed
- THEN it exits 2 and names the missing package, with no traceback

### Requirement: Offline and dependency-light

The checker and its tests MUST run offline, without Docker, network access or secrets. The checker MUST use only the Python standard library plus `yaml` and `jsonschema`, which CI installs from apt (`python3-yaml`, `python3-jsonschema`). The unit tests MUST create their fixtures in temporary directories and MUST NOT write into the repository tree.

#### Scenario: Unit tests in temp dirs (M-unit)
- GIVEN `test_check.py` runs
- THEN it creates module fixtures under a temporary directory and removes them, leaving `git status` unchanged

#### Scenario: No network (M-unit)
- GIVEN the test run in a network-less sandbox
- THEN it passes

### Requirement: Module contract versioning

The contract version MUST appear in the directory path (`contracts/module/v1alpha1/`) and in each schema `$id`. A change that breaks a rule in this spec MUST bump the version directory rather than edit `v1alpha1` in place once it is released.

#### Scenario: Version in path and $id (M-example)
- GIVEN `contracts/module/v1alpha1/`
- THEN every schema's `$id` contains `v1alpha1`

## Open questions

Resolved in design (no longer open): unknown `meta.yml` keys (allowed), A2A card and part shapes and card fixture path, server start command (`baqueano-agent`) and client (`baqueano-a2a`), empty module glob (not an error), non-JSON mode meaning (any media type other than `application/json`), `agent_url` mapping.

Still open (from design risks, not blocking this change):

- Port clashes on host-network engines (Apptainer).
- How a local `BAQUEANO_LINEAGE_STORE` reaches the container (mount vs object-store URL).
