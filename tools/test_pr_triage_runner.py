#!/usr/bin/env python3
"""Regression tests for tools/pr_triage_runner.py safety invariants."""
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

TOOLS_DIR = str(Path(__file__).resolve().parent)
if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)

# Verify module imports cleanly even without GH_TOKEN set
with mock.patch.dict(os.environ, {"GH_TOKEN": "", "GITHUB_TOKEN": ""}, clear=False):
    import pr_triage_runner as ptr


class PrTriageRunnerSafetyTests(unittest.TestCase):
    def setUp(self):
        ptr._config = None

    def test_config_protected_fails_closed_on_malformed_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "triage_config.json"
            cfg.write_text("{broken json", encoding="utf-8")
            with mock.patch.object(ptr, "_config_file", return_value=str(cfg)):
                with self.assertRaises(RuntimeError):
                    ptr.config_protected()

    def test_config_protected_rejects_bool_and_non_int_entries(self):
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "triage_config.json"
            cfg.write_text(json.dumps({"wildcard_holds": [True], "drafts_parked": []}), encoding="utf-8")
            with mock.patch.object(ptr, "_config_file", return_value=str(cfg)):
                with self.assertRaises(RuntimeError):
                    ptr.config_protected()

    def test_config_protected_loads_valid_holds(self):
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "triage_config.json"
            cfg.write_text(json.dumps({"wildcard_holds": [101], "drafts_parked": [202]}), encoding="utf-8")
            with mock.patch.object(ptr, "_config_file", return_value=str(cfg)):
                self.assertEqual(ptr.config_protected(), {101, 202})

    def test_parse_reset_wait_handles_non_numeric_and_missing(self):
        self.assertEqual(ptr._parse_reset_wait("not-a-number", 300, 900), 300)
        self.assertEqual(ptr._parse_reset_wait("", 120, 600), 120)
        self.assertEqual(ptr._parse_reset_wait(None, 300, 900), 300)

    def test_no_silent_close_when_comment_post_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            survey = Path(tmp) / "survey.json"
            log_path = Path(tmp) / "triage.log"
            survey.write_text(json.dumps([{
                "number": 9999,
                "title": "old failing pr",
                "createdAt": "2025-01-01T00:00:00Z",
                "updatedAt": "2025-01-01T00:00:00Z",
                "_labels": [],
                "_ci_rollup": "FAILURE",
                "_suite_concls": {"FAILURE": 1},
                "mergeable": "MERGEABLE",
                "mergeStateStatus": "CLEAN",
                "author": {"login": "tester"},
            }]), encoding="utf-8")
            calls = []
            def fake_rest(path, method="GET", body=None):
                calls.append((method, path))
                if method == "GET" and path.endswith("/issues/9999"):
                    return 200, {"state": "open", "labels": []}
                if method == "GET" and "/events" in path:
                    return 200, []
                if method == "GET" and "/comments" in path:
                    return 200, []
                if method == "POST" and "/comments" in path:
                    return 500, None
                raise AssertionError(f"Unexpected call after comment failure: {method} {path}")

            with mock.patch.object(ptr, "TOKEN", "fake-tok"),                  mock.patch.object(ptr, "LOG", str(log_path)),                  mock.patch.object(ptr, "_config_file", return_value=None),                  mock.patch.object(ptr, "rest", side_effect=fake_rest),                  mock.patch.object(sys, "argv", ["pr_triage_runner.py", "--execute", "--survey", str(survey)]):
                ptr.main()
            self.assertFalse(any(m == "PATCH" for m, _ in calls))

    def test_live_protected_label_blocks_close(self):
        with tempfile.TemporaryDirectory() as tmp:
            survey = Path(tmp) / "survey.json"
            log_path = Path(tmp) / "triage.log"
            survey.write_text(json.dumps([{
                "number": 8888,
                "title": "stale snapshot pr",
                "createdAt": "2025-01-01T00:00:00Z",
                "updatedAt": "2025-01-01T00:00:00Z",
                "_labels": [],
                "_ci_rollup": "FAILURE",
                "_suite_concls": {"FAILURE": 1},
                "mergeable": "MERGEABLE",
                "mergeStateStatus": "CLEAN",
                "author": {"login": "tester"},
            }]), encoding="utf-8")
            calls = []
            def fake_rest(path, method="GET", body=None):
                calls.append((method, path))
                if method == "GET" and path.endswith("/issues/8888"):
                    return 200, {"state": "open", "labels": [{"name": "triage:keep"}]}
                raise AssertionError(f"Should have skipped protected live PR: {method} {path}")

            with mock.patch.object(ptr, "TOKEN", "fake-tok"),                  mock.patch.object(ptr, "LOG", str(log_path)),                  mock.patch.object(ptr, "_config_file", return_value=None),                  mock.patch.object(ptr, "rest", side_effect=fake_rest),                  mock.patch.object(sys, "argv", ["pr_triage_runner.py", "--execute", "--survey", str(survey)]):
                ptr.main()
            self.assertEqual(calls, [("GET", f"/repos/{ptr.REPO}/issues/8888")])


if __name__ == "__main__":
    unittest.main()
