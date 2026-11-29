# Module contract (v1alpha1)

A baqueano agent module is an nf-core-style process whose script talks to an agent over A2A.
This document defines the directory layout, the metadata and schema rules, and the image contract.
The contract is versioned in its path and in each schema `$id`: `contracts/module/v1alpha1/`.

`contracts/module/v1alpha1/example/` is a static, non-runnable skeleton that follows these rules.
`scripts/modules/check.py` checks a module directory offline:

```sh
python3 -I scripts/modules/check.py contracts/module/v1alpha1/example
```

## Directory layout

A module directory MUST contain:

```text
main.nf                  process definition (nf-core/modules layout)
meta.yml                 module metadata
input.schema.json        JSON Schema for the input data part
output.schema.json       JSON Schema for the output artifact
examples/input.json      an instance of input.schema.json
examples/output.json     an instance of output.schema.json
```

It MAY contain `examples/agent-card.json`, an example A2A agent card (see below).

## meta.yml

`meta.yml` MUST parse as YAML and validate against `contracts/module/v1alpha1/meta.schema.json`.
The schema is found by file name; no key is added to nf-core's layout.

Required keys:

| Key | Rule |
|---|---|
| `name` | non-empty string |
| `description` | non-empty string |
| `keywords` | array of at least 3 strings, none equal to `example` |
| `authors` | array of at least 1 string |
| `output` | array |
| `tools` | array |

Unknown top-level keys are allowed. The schema does not set `additionalProperties: false`,
because nf-core `meta.yml` files carry optional keys.

## Input and output schemas

`input.schema.json` and `output.schema.json` MUST:

- declare `"$schema": "https://json-schema.org/draft/2020-12/schema"`;
- declare an absolute-URI `$id` that contains `v1alpha1`;
- have `"type": "object"` at the root;
- pass the Draft 2020-12 meta-schema;
- use only local `$ref` values (starting with `#`). Remote references are rejected, because the checker runs offline.

Each schema is also validated against `contracts/module/v1alpha1/io.schema.json`.

## Example instances

`examples/input.json` and `examples/output.json` MUST be present and validate against their schemas.

`examples/agent-card.json` is optional. When present, `skills` MUST be an array of exactly one item,
and that item's `inputModes` and `outputModes` MUST be non-empty arrays containing only `application/json`.
No other card field is constrained, so A2A v1.0 and v0.3 cards both pass when they otherwise conform.

## Image contract

A module's container image MUST provide:

- **`baqueano-agent` on `PATH`.** It takes no arguments and is started by the module script, not by the image ENTRYPOINT. Engines treat ENTRYPOINT differently (Singularity `exec` ignores it), so the start command is explicit.
- **Port.** It reads `A2A_PORT` (default `8080`) and binds `127.0.0.1:${A2A_PORT}`.
- **Shutdown.** It stops on SIGTERM.
- **Skill.** It declares exactly one skill. Input is one message with a JSON data part (`{"data": <object>, "mediaType": "application/json"}` in A2A v1.0). Output is a JSON artifact of the same shape.
- **Model endpoint.** It reads `OPENAI_BASE_URL`.
- **Tools.** It spawns `baqueano-mcp` over stdio, with `BAQUEANO_LINEAGE_STORE` set to the lineage store.
- **Client.** It also carries `baqueano-a2a` on `PATH`:

  ```text
  baqueano-a2a send --agent URL --input FILE --output FILE [--timeout SECS=60]
  ```

  The client polls `URL/.well-known/agent-card.json` until it returns HTTP 200. Any failure exits non-zero. A direct message reply whose data part is a JSON object is accepted as the output; a reply without one exits non-zero.

A `main.nf` MUST reference `A2A_PORT`. It MUST read the agent URL from `task.ext.agent_url`, and it MUST NOT read `params` directly:

- when `task.ext.agent_url` is empty, the task starts `baqueano-agent` on `127.0.0.1:${A2A_PORT}` and sends to it;
- when it is set, no server starts and the task sends to that base URL. The remote agent brings its own lineage store; only the input data part is sent.

`task.ext.a2a_port` overrides the local port (default `8080`), for engines that share the host network.

## Pipeline mapping

The pipeline keeps its own parameter and maps it to each module with `modules.config`:

```groovy
process {
    withName: 'BAQUEANO_EXAMPLE' {
        ext.agent_url = params.agent_url
    }
}
```

This is the nf-core pattern: a module does not assume that a parent workflow's named `params` are visible to it.

## Checker

`python3 -I scripts/modules/check.py MODULE_DIR...`

| Exit | Meaning |
|---|---|
| `0` | every directory passes (`ok DIR` on stdout) |
| `1` | at least one contract check failed; each failure is `<file>: <message> at <json-pointer>` on stderr, and the directory prints `FAIL DIR` |
| `2` | usage error, a path that is not a directory, a missing Python module (`python3-yaml` or `python3-jsonschema`), or an unloadable contract schema |

The checker reports every failure in every directory and never prints a traceback for bad input.
It needs no Docker, network or secrets.

## Versioning

The contract version is in the directory path (`contracts/module/v1alpha1/`) and in each schema `$id`.
Once a version is released, a change that breaks a rule above MUST go into a new version directory
instead of editing the released one in place.
