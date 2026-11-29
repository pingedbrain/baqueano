# Design: module-contract

## Technical Approach

Contract first: three v1alpha1 schemas, a skeleton module, `docs/module-contract.md`, and an offline checker in the CI `test` job.

## Verified A2A facts

| Fact | v1.0 [1] | v0.3 [2] |
|---|---|---|
| Card location | `/.well-known/agent-card.json` | same |
| Skill modes | `skills[].inputModes/outputModes` (media types) | same |
| Endpoint/version | `supportedInterfaces[]{url, protocolBinding, protocolVersion}` | top-level `protocolVersion`, `url`, `preferredTransport` |
| JSON part | `{"data": <any>, "mediaType": "application/json"}` | `{"kind": "data", "data": {object}}` |
| Version header | `A2A-Version`, empty means `0.3` | n/a |

[1] https://a2a-protocol.org/latest/specification/ (1.0.0: §8.2, §4.4, App. A.2.1), [2] https://a2a-protocol.org/v0.3.0/specification/

Unverified: example 6.8 in [1] puts `mediaType` inside `metadata`, which contradicts App. A. We follow App. A. Also unchecked: where a dual-version server publishes its v0.3 card. Both belong to the client change.

Consequences: I/O schemas need `type: object`, because v0.3 `data` must be an object. The card schema checks only `skills`, so both card shapes pass.

## Architecture Decisions

| Topic | Decision | Rationale |
|---|---|---|
| Server start | `baqueano-agent` on `PATH`, no args. It reads `A2A_PORT`, `OPENAI_BASE_URL`, `BAQUEANO_LINEAGE_STORE`, binds `127.0.0.1:$A2A_PORT` and stops on SIGTERM | Engines handle ENTRYPOINT differently (Singularity exec ignores it). A non-Rust image needs only a one-line shim |
| Client | `baqueano-a2a` on `PATH` in the image: `send --agent URL --input FILE --output FILE [--timeout SECS=60]`. It polls the card until HTTP 200, and any failure exits non-zero | Lineage records the image digest, so the client version is captured. No curl needed. Flags may change within v1alpha1 |
| Port | `A2A_PORT`, default `8080`, can be overridden | Docker gives each task its own network namespace |
| `agent_url` | `main.nf` reads `task.ext.agent_url`, which `modules.config` sets from `params.agent_url`. If it is set: no server, send to that base URL | nf-core: "Do not assume that named `params` defined in the parent workflow will be passed to the module" [3]. Different agents per module |
| Remote lineage | The remote agent brings its own store. The message carries only the input data part | Nothing secret leaves the task. Auth waits for v0.6 |
| meta.yml | Our own subset of nf-core's required keys (`name`, `description`, `keywords` ≥3 and not `example`, `authors`, `output`, `tools`). Extra keys allowed, no new keys, schemas found by file name | nf-core meta-schema: Draft 2020-12, top level does not set `additionalProperties: false` [4]. Vendoring it would break the 800-line budget |
| Deps | apt `python3-jsonschema` (noble 4.10.3, main) and `python3-yaml`. Missing import: exit 2 with an install hint | `-I` hides user-site pip installs (confirmed locally). Use only `Draft202012Validator.check_schema` and `iter_errors` |
| `$ref` | Only `#…` refs | jsonschema 4.10 fetches remote refs, and we stay offline |
| `$id` | Contract: `https://raw.githubusercontent.com/pingedbrain/baqueano/main/contracts/module/v1alpha1/<file>`. Module schemas: an absolute-URI `$id` and `$schema` = `https://json-schema.org/draft/2020-12/schema` | Resolvable, version in the path |

[3] https://nf-co.re/docs/specifications/components/modules/module-parameters, [4] https://raw.githubusercontent.com/nf-core/modules/master/modules/meta-schema.json

## Data Flow

    script ─(no ext.agent_url)─> baqueano-agent & ─> baqueano-mcp (stdio)
       └─ baqueano-a2a send ─ card poll ─ message{data} ─> artifact{data} ─> ${prefix}.json

## Checker Interface

`python3 -I scripts/modules/check.py MODULE_DIR...`:
1. `meta.yml`: safe-load, validate against `meta.schema.json`.
2. `{input,output}.schema.json`: validate against `io.schema.json`, run `check_schema`, apply the `$ref` rule.
3. `examples/{input,output}.json` are required and validated against their schemas. `examples/agent-card.json` is optional and must have exactly one skill with `application/json` in both modes.
4. `main.nf` must contain `A2A_PORT` and `agent_url`.

Output follows `scripts/fixtures/check.py`: stderr gets `<file>: <message> at <json-pointer>`, stdout gets `ok DIR` or `FAIL DIR`. Exit codes: 0 ok, 1 any failure, 2 for usage errors, missing deps or a bad contract schema. No tracebacks on bad input.

## File Changes

| File | Action |
|---|---|
| `docs/module-contract.md` | Create |
| `contracts/module/v1alpha1/{meta,io,agent-card}.schema.json` | Create |
| `contracts/module/v1alpha1/example/{main.nf,meta.yml,input.schema.json,output.schema.json,examples/*.json}` | Create |
| `scripts/modules/{check.py,test_check.py}` | Create |
| `.github/workflows/ci.yml` (`test`) | Modify |
| `ROADMAP.md` | Modify |

CI, after the release checks:

    - run: sudo apt-get update && sudo apt-get install -y --no-install-recommends python3-jsonschema python3-yaml
    - run: python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'
    - run: shopt -s nullglob; python3 -I scripts/modules/check.py contracts/module/v1alpha1/example modules/baqueano/*/

## Testing Strategy

| Layer | What | Approach |
|---|---|---|
| Unit (subprocess) | Example passes. Broken copies fail and name the file: missing schema, bad meta.yml, two-skill card, remote `$ref`, no `A2A_PORT`. No args gives 2. Hidden `jsonschema` gives 2 | `unittest` with `tempfile.TemporaryDirectory()` copies, as in `scripts/release/test_check.py`. Hide the import with `sys.modules['jsonschema']=None` plus `runpy`. Tests come first |

## Migration / Rollout

No migration required.

## Open Questions

- [ ] Port clashes on host-network engines (Apptainer).
- [ ] How a local `BAQUEANO_LINEAGE_STORE` reaches the container (mount vs object-store URL).
- [ ] The spec says `params.agent_url` in `main.nf`. Reconcile it to `task.ext.agent_url`. The checker's `agent_url` match accepts both.
