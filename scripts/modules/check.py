#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Offline checker for baqueano module directories (module contract v1alpha1).

Usage: python3 -I scripts/modules/check.py MODULE_DIR...

Needs no Docker and no network. Uses the stdlib plus yaml and jsonschema (apt: python3-yaml,
python3-jsonschema). Exit codes: 0 all pass, 1 a contract check failed, 2 usage or environment error.
Failures print "<file>: <message> at <json-pointer>" to stderr and "ok DIR" / "FAIL DIR" to stdout.
"""

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
CONTRACT = os.path.join(HERE, "..", "..", "contracts", "module", "v1alpha1")
DRAFT_2020 = "https://json-schema.org/draft/2020-12/schema"
REQUIRED_FILES = ("main.nf", "meta.yml", "input.schema.json", "output.schema.json",
                  os.path.join("examples", "input.json"), os.path.join("examples", "output.json"))
OPTIONAL_CARD = os.path.join("examples", "agent-card.json")

try:
    import yaml
except ImportError:
    yaml = None
try:
    import jsonschema
except ImportError:
    jsonschema = None


def usage(message=None):
    if message:
        sys.stderr.write(f"error: {message}\n")
    sys.stderr.write("usage: check.py MODULE_DIR...\n")
    return 2


def pointer(parts):
    return "/" + "/".join(str(p).replace("~", "~0").replace("/", "~1") for p in parts)


def load_json(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def load_contract_schemas():
    names = ("meta", "io", "agent-card")
    schemas = {}
    for name in names:
        schemas[name] = load_json(os.path.join(CONTRACT, f"{name}.schema.json"))
        jsonschema.Draft202012Validator.check_schema(schemas[name])
    return schemas


def iter_errors(schema, instance):
    return sorted(jsonschema.Draft202012Validator(schema).iter_errors(instance), key=lambda e: list(e.path))


def remote_refs(node, out):
    """Collect every $ref value that is not a local JSON pointer."""
    if isinstance(node, dict):
        for key, value in node.items():
            if key == "$ref" and not (isinstance(value, str) and value.startswith("#")):
                out.append(value)
            else:
                remote_refs(value, out)
    elif isinstance(node, list):
        for item in node:
            remote_refs(item, out)
    return out


class Module:
    """Collects contract errors for one module directory as (file, message, pointer) tuples."""

    def __init__(self, root, schemas):
        self.root = root
        self.schemas = schemas
        self.errors = []

    def fail(self, rel, message, parts=()):
        self.errors.append((os.path.join(self.root, rel), message, pointer(parts)))

    def run(self):
        for rel in REQUIRED_FILES:
            if not os.path.isfile(os.path.join(self.root, rel)):
                self.fail(rel, "missing required file")
        if os.path.isfile(os.path.join(self.root, "meta.yml")):
            self.check_meta()
        io_schemas = {}
        for name in ("input", "output"):
            io_schemas[name] = self.check_io_schema(f"{name}.schema.json")
        for name, schema in io_schemas.items():
            if schema is not None:
                self.check_example(os.path.join("examples", f"{name}.json"), schema)
        self.check_card()
        self.check_main_nf()
        return self.errors

    def read_file(self, rel):
        try:
            with open(os.path.join(self.root, rel), encoding="utf-8") as handle:
                return handle.read()
        except (OSError, UnicodeDecodeError) as exc:
            self.fail(rel, f"cannot read file: {exc.__class__.__name__}")
            return None

    def check_meta(self):
        text = self.read_file("meta.yml")
        if text is None:
            return
        try:
            data = yaml.safe_load(text)
        except yaml.YAMLError as exc:
            self.fail("meta.yml", f"not valid YAML: {(str(exc).strip() or 'syntax error').splitlines()[0]}")
            return
        for err in iter_errors(self.schemas["meta"], data):
            self.fail("meta.yml", err.message, err.absolute_path)

    def check_io_schema(self, rel):
        schema = self.load_json_file(rel)
        if schema is None:
            return None
        before = len(self.errors)
        for err in iter_errors(self.schemas["io"], schema):
            self.fail(rel, err.message, err.absolute_path)
        try:
            jsonschema.Draft202012Validator.check_schema(schema)
        except jsonschema.exceptions.SchemaError as exc:
            self.fail(rel, f"invalid JSON Schema: {exc.message}", exc.path)
        for ref in remote_refs(schema, []):
            self.fail(rel, f"remote $ref {ref!r} is not allowed; use a local '#...' reference")
        return None if len(self.errors) > before else schema

    def load_json_file(self, rel):
        try:
            return load_json(os.path.join(self.root, rel))
        except (OSError, UnicodeDecodeError, ValueError) as exc:
            self.fail(rel, f"not valid JSON: {exc}")
            return None

    def check_example(self, rel, schema):
        instance = self.load_json_file(rel)
        if instance is None:
            return
        for err in iter_errors(schema, instance):
            self.fail(rel, err.message, err.absolute_path)

    def check_card(self):
        if not os.path.exists(os.path.join(self.root, OPTIONAL_CARD)):
            return
        card = self.load_json_file(OPTIONAL_CARD)
        if card is None:
            return
        for err in iter_errors(self.schemas["agent-card"], card):
            if err.validator in ("minItems", "maxItems") and list(err.path) == ["skills"]:
                message = f"skills has {len(card['skills'])} item(s), expected exactly 1"
            else:
                message = err.message
            self.fail(OPTIONAL_CARD, message, err.absolute_path)

    def check_main_nf(self):
        text = self.read_file("main.nf")
        if text is None:
            return
        for token in ("A2A_PORT", "agent_url"):
            if token not in text:
                self.fail("main.nf", f"missing reference to {token}")


def check_dir(root, schemas):
    try:
        return Module(root, schemas).run()
    except Exception as exc:  # a contract check must never traceback on bad input
        return [(root, f"internal checker error: {exc.__class__.__name__}: {exc}", "/")]


def main(argv):
    if not argv:
        return usage()
    missing = [name for name in ("yaml", "jsonschema") if globals()[name] is None]
    if missing:
        names = ", ".join(missing)
        sys.stderr.write(f"error: missing Python module(s): {names}; "
                         f"install apt packages " + " ".join(f"python3-{n}" for n in missing) + "\n")
        return 2
    for path in argv:
        if not os.path.isdir(path):
            return usage(f"not a directory: {path}")
    try:
        schemas = load_contract_schemas()
    except (OSError, ValueError, jsonschema.exceptions.SchemaError) as exc:
        sys.stderr.write(f"error: cannot load contract schemas from {CONTRACT}: {exc}\n")
        return 2
    status = 0
    for root in argv:
        errors = check_dir(root, schemas)
        for file, message, at in errors:
            sys.stderr.write(f"{file}: {message} at {at}\n")
        if errors:
            status = 1
            print(f"FAIL {root}")
        else:
            print(f"ok {root}")
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
