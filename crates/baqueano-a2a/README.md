# baqueano-a2a

A minimal A2A client for baqueano module scripts. It sends one JSON object to an agent and writes
the first JSON object it gets back to a file.

> **Status: pre-alpha.** Options may change before 1.0.

## Install

```sh
cargo install baqueano-a2a
```

## Usage

```sh
baqueano-a2a send --agent http://127.0.0.1:8080 --input in.json --output out.json [--timeout 60]
```

- `--agent URL`: the agent's base URL (`http` or `https`, with a host).
- `--input FILE`: a file holding one JSON object. It is sent as the single data part of one message.
- `--output FILE`: receives the returned JSON object followed by a newline. It is written atomically
  through a temporary file in the same directory, and only if the run finishes before the deadline.
- `--timeout SECS`: one deadline for the whole run (card, send and polls). A positive whole number
  of seconds; the default is `60`.

## Protocol

The client fetches `{agent}/.well-known/agent-card.json` and retries while the response is not
HTTP 200 or the connection fails. It then picks a JSON-RPC interface in this order:

1. A v1.0 interface (`supportedInterfaces` entry with `protocolBinding` `JSONRPC` and
   `protocolVersion` `1.0`). The client sends `SendMessage` with the `A2A-Version: 1.0` header.
2. A v0.3 interface: a `supportedInterfaces` entry with `protocolVersion` `0.3`, or a v0.3 card
   whose top-level `url` (or `additionalInterfaces`) is JSON-RPC. The client sends `message/send`.

The client never selects HTTP+JSON or gRPC bindings. If a card offers none of the supported
interfaces, the run fails before any request is sent.

The send is blocking. The client polls `GetTask` or `tasks/get` while the task is `submitted` or
`working`, starting at 100 ms and doubling up to 2 s. Each completed task yields its first artifact
that has a data part.

A send that answers with a message instead of a task is also accepted: if the first data part of
the message is a JSON object, that object is the output and no poll is made. A message without a
JSON-object data part is an error.

Failed, canceled, rejected, `input-required` and `auth-required` tasks are errors and are not
polled further. Unknown states are protocol errors.

## Exit codes

| Code | Meaning |
|------|---------|
| `0` | Success; `--output` written. |
| `1` | Runtime failure: timeout, no supported interface, unsuccessful task, protocol or JSON-RPC error, no JSON artifact, HTTP or content-type error, oversized response, or output write failure. |
| `2` | Usage or input error, reported before any request. |

Each failure prints one line to stderr starting with `baqueano-a2a:`. Response bodies, headers and
URL credentials are never printed. Response bodies are limited to 8 MiB.

## Out of scope

Authentication. The client reads no credentials from the environment and has no auth flow; an
agent that requires authentication fails with `auth-required`.
