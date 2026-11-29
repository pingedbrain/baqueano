# SPDX-License-Identifier: Apache-2.0
"""Tests for scripts/modules/check.py: run it against temp copies of the example module.

Run: python3 -I -m unittest discover -s scripts/modules -p 'test_*.py'
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
CHECK = os.path.join(HERE, "check.py")
EXAMPLE = os.path.join(REPO, "contracts", "module", "v1alpha1", "example")
DRAFT_2020 = "https://json-schema.org/draft/2020-12/schema"


def run_check(*args):
    return subprocess.run([sys.executable, "-I", CHECK, *args], capture_output=True, text=True, check=False)


def read_json(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def write_json(path, value):
    write(path, json.dumps(value, indent=2) + "\n")


def write(path, text):
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)


class ModuleCheckTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.module = os.path.join(self._tmp.name, "example")
        shutil.copytree(EXAMPLE, self.module)

    def path(self, *parts):
        return os.path.join(self.module, *parts)

    def assertFails(self, needle, result):
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(needle, result.stderr)
        self.assertNotIn("Traceback", result.stderr)

    def test_example_passes(self):
        result = run_check(EXAMPLE)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"ok {EXAMPLE}", result.stdout)

    def test_missing_meta_yml_fails(self):
        os.remove(self.path("meta.yml"))
        self.assertFails("meta.yml", run_check(self.module))

    def test_missing_output_schema_fails(self):
        os.remove(self.path("output.schema.json"))
        self.assertFails("output.schema.json", run_check(self.module))

    def test_missing_example_output_fails(self):
        os.remove(self.path("examples", "output.json"))
        self.assertFails("examples/output.json", run_check(self.module))

    def test_unparseable_meta_yml_fails(self):
        write(self.path("meta.yml"), "name: [unclosed\n")
        self.assertFails("meta.yml", run_check(self.module))

    def test_meta_without_name_fails(self):
        with open(self.path("meta.yml"), encoding="utf-8") as handle:
            lines = handle.read().splitlines(keepends=True)
        write(self.path("meta.yml"), "".join(line for line in lines if not line.startswith("name:")))
        result = run_check(self.module)
        self.assertFails("meta.yml", result)
        self.assertIn("name", result.stderr)

    def test_unknown_meta_key_passes(self):
        with open(self.path("meta.yml"), "a", encoding="utf-8") as handle:
            handle.write("identifier: baqueano/example\n")
        result = run_check(self.module)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_schema_not_draft_2020_fails(self):
        for label, change in (("draft-07", "http://json-schema.org/draft-07/schema#"), ("absent", None)):
            with self.subTest(label=label):
                path = self.path("input.schema.json")
                schema = read_json(path)
                if change is None:
                    del schema["$schema"]
                else:
                    schema["$schema"] = change
                write_json(path, schema)
                self.assertFails("input.schema.json", run_check(self.module))
                schema["$schema"] = DRAFT_2020
                write_json(path, schema)

    def test_root_not_object_fails(self):
        path = self.path("output.schema.json")
        schema = read_json(path)
        schema["type"] = "array"
        write_json(path, schema)
        self.assertFails("output.schema.json", run_check(self.module))

    def test_missing_or_wrong_id_fails(self):
        path = self.path("output.schema.json")
        original = read_json(path)
        for label, edit in (("missing", lambda s: s.pop("$id")),
                            ("no-version", lambda s: s.__setitem__("$id", "https://example.com/x.json"))):
            with self.subTest(label=label):
                schema = dict(original)
                edit(schema)
                write_json(path, schema)
                self.assertFails("output.schema.json", run_check(self.module))

    def test_malformed_schema_fails(self):
        path = self.path("input.schema.json")
        schema = read_json(path)
        schema["required"] = "name"
        write_json(path, schema)
        self.assertFails("input.schema.json", run_check(self.module))

    def test_remote_ref_fails(self):
        path = self.path("input.schema.json")
        schema = read_json(path)
        schema["properties"]["remote"] = {"$ref": "https://example.com/x.json"}
        write_json(path, schema)
        self.assertFails("input.schema.json", run_check(self.module))

    def test_invalid_example_output_fails(self):
        write_json(self.path("examples", "output.json"), {"unexpected": True})
        result = run_check(self.module)
        self.assertFails("examples/output.json", result)

    def card(self, skills):
        write_json(self.path("examples", "agent-card.json"), {"name": "example", "skills": skills})

    def skill(self, modes=("application/json",)):
        return {"id": "run", "name": "run", "description": "Run.", "tags": [],
                "inputModes": list(modes), "outputModes": list(modes)}

    def test_card_with_one_skill_passes(self):
        self.card([self.skill()])
        result = run_check(self.module)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_card_with_zero_skills_fails(self):
        self.card([])
        self.assertFails("agent-card.json", run_check(self.module))

    def test_card_with_two_skills_fails(self):
        self.card([self.skill(), self.skill()])
        self.assertFails("agent-card.json", run_check(self.module))

    def test_card_with_text_plain_mode_fails(self):
        self.card([self.skill(("text/plain",))])
        self.assertFails("agent-card.json", run_check(self.module))

    def test_card_with_extra_field_passes(self):
        write_json(self.path("examples", "agent-card.json"),
                   {"name": "example", "protocolVersion": "1.0", "x-extra": 1, "skills": [self.skill()]})
        result = run_check(self.module)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_main_nf_without_a2a_port_fails(self):
        text = read_text(self.path("main.nf")).replace("A2A_PORT", "PORT")
        write(self.path("main.nf"), text)
        self.assertFails("main.nf", run_check(self.module))

    def test_main_nf_without_agent_url_fails(self):
        text = read_text(self.path("main.nf")).replace("agent_url", "remote")
        write(self.path("main.nf"), text)
        self.assertFails("main.nf", run_check(self.module))

    def test_two_dirs_one_broken_reports_both(self):
        good = os.path.join(self._tmp.name, "good")
        bad = os.path.join(self._tmp.name, "bad")
        shutil.copytree(EXAMPLE, good)
        shutil.copytree(EXAMPLE, bad)
        os.remove(os.path.join(bad, "main.nf"))
        result = run_check(good, bad)
        self.assertFails("main.nf", result)
        self.assertIn(f"ok {good}", result.stdout)
        self.assertIn(f"FAIL {bad}", result.stdout)

    def test_no_arguments_exits_2_with_usage(self):
        result = run_check()
        self.assertEqual(result.returncode, 2)
        self.assertIn("usage", result.stderr.lower())
        self.assertNotIn("Traceback", result.stderr)

    def test_nonexistent_path_exits_2(self):
        missing = os.path.join(self._tmp.name, "nope")
        result = run_check(missing)
        self.assertEqual(result.returncode, 2)
        self.assertIn("nope", result.stderr)
        self.assertNotIn("Traceback", result.stderr)

    def test_missing_jsonschema_exits_2_without_traceback(self):
        wrapper = ("import runpy, sys; sys.modules['jsonschema'] = None; "
                   "sys.argv = [sys.argv[1], sys.argv[2]]; "
                   "runpy.run_path(sys.argv[0], run_name='__main__')")
        result = subprocess.run([sys.executable, "-I", "-c", wrapper, CHECK, EXAMPLE],
                                capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("jsonschema", result.stderr)
        self.assertNotIn("Traceback", result.stderr)


def read_text(path):
    with open(path, encoding="utf-8") as handle:
        return handle.read()


if __name__ == "__main__":
    unittest.main()
