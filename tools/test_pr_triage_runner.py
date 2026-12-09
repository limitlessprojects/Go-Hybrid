"""Offline regression tests for tools/pr_triage_runner.py."""
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pr_triage_runner as tr


class PrTriageRunnerTests(unittest.TestCase):
    def setUp(self):
        tr._config = None

    def test_config_protected_fails_closed_on_invalid_json(self):
        with tempfile.TemporaryDirectory() as td:
            bad = os.path.join(td, "triage_config.json")
            Path(bad).write_text("{broken json", encoding="utf-8")
            with mock.patch.object(tr, "_config_file", return_value=bad):
                with self.assertRaises(RuntimeError):
                    tr.config_protected()

    def test_reopened_recently_allows_empty_events_list(self):
        with mock.patch.object(tr, "rest", return_value=(200, [])):
            self.assertFalse(tr.reopened_recently(123))
        with mock.patch.object(tr, "rest", return_value=(500, None)):
            self.assertTrue(tr.reopened_recently(123))

    def test_negative_max_exits_2(self):
        with mock.patch.object(sys, "argv", ["pr_triage_runner.py", "--dry", "--max", "-1"]):
            with self.assertRaises(SystemExit) as cm:
                tr.main()
            self.assertEqual(cm.exception.code, 2)

    def test_label_only_skips_closes_even_with_execute(self):
        with tempfile.TemporaryDirectory() as td:
            survey = os.path.join(td, "survey.json")
            log_path = os.path.join(td, "triage.log")
            sample = [{
                "number": 500, "title": "old failing pr",
                "createdAt": "2020-01-01T00:00:00Z", "updatedAt": "2020-01-01T00:00:00Z",
                "author": {"login": "bob"}, "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN",
                "_ci_rollup": "FAILURE", "_suite_concls": {}, "_labels": [],
            }]
            Path(survey).write_text(json.dumps(sample), encoding="utf-8")
            calls = []
            def fake_rest(path, method="GET", body=None):
                calls.append((method, path))
                if method == "GET" and path.endswith("/issues/500"):
                    return 200, {"state": "open"}
                if method == "GET" and "/events" in path:
                    return 200, []
                if method == "GET" and "/comments" in path:
                    return 200, []
                return 201, {}
            with mock.patch.object(tr, "rest", side_effect=fake_rest),                  mock.patch.object(tr, "config_protected", return_value=set()),                  mock.patch.object(tr, "LOG", log_path),                  mock.patch.object(tr, "TOKEN", "tok"),                  mock.patch.object(sys, "argv", ["pr_triage_runner.py", "--execute", "--label-only", "--survey", survey]):
                tr.main()
            self.assertFalse(any(m in ("POST", "PATCH") for m, _ in calls), f"unexpected write calls: {calls}")

    def test_comment_failure_aborts_close_no_silent_close(self):
        with tempfile.TemporaryDirectory() as td:
            survey = os.path.join(td, "survey.json")
            log_path = os.path.join(td, "triage.log")
            sample = [{
                "number": 501, "title": "old failing pr",
                "createdAt": "2020-01-01T00:00:00Z", "updatedAt": "2020-01-01T00:00:00Z",
                "author": {"login": "bob"}, "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN",
                "_ci_rollup": "FAILURE", "_suite_concls": {}, "_labels": [],
            }]
            Path(survey).write_text(json.dumps(sample), encoding="utf-8")
            calls = []
            def fake_rest(path, method="GET", body=None):
                calls.append((method, path))
                if method == "GET" and path.endswith("/issues/501"):
                    return 200, {"state": "open"}
                if method == "GET" and "/events" in path:
                    return 200, []
                if method == "GET" and "/comments" in path:
                    return 200, []
                if method == "POST" and "/comments" in path:
                    return 500, None
                return 200, {}
            with mock.patch.object(tr, "rest", side_effect=fake_rest),                  mock.patch.object(tr, "config_protected", return_value=set()),                  mock.patch.object(tr, "LOG", log_path),                  mock.patch.object(tr, "TOKEN", "tok"),                  mock.patch.object(sys, "argv", ["pr_triage_runner.py", "--execute", "--survey", survey]):
                tr.main()
            self.assertFalse(any(m == "PATCH" for m, _ in calls), f"PATCH should not run when comment fails: {calls}")


if __name__ == "__main__":
    unittest.main()
