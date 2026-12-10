import json
import tempfile
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest import mock

from tools import pr_triage_runner as runner


def _make_pr(number=101, age_days=12, idle_days=12, ci="FAILURE",
             mergeable="MERGEABLE", labels=None, title="fix: demo"):
    now = datetime.now(timezone.utc)
    return {
        "number": number,
        "title": title,
        "createdAt": (now - timedelta(days=age_days)).isoformat(),
        "updatedAt": (now - timedelta(days=idle_days)).isoformat(),
        "_age_days": float(age_days),
        "_idle_days": float(idle_days),
        "_ci_rollup": ci,
        "_suite_concls": {"FAILURE": 1} if ci == "FAILURE" else {},
        "_labels": list(labels or []),
        "mergeable": mergeable,
        "mergeStateStatus": "DIRTY" if mergeable == "CONFLICTING" else "CLEAN",
        "author": {"login": "alice"},
    }


class PrTriageRunnerHardeningTests(unittest.TestCase):
    def setUp(self):
        runner._config = None
        runner.rest_used = 0

    def tearDown(self):
        runner._config = None

    def test_config_protected_fails_closed_when_missing(self):
        with mock.patch.object(runner, "_config_file", return_value=None):
            with self.assertRaises(SystemExit):
                runner.config_protected()

    def test_config_protected_fails_closed_on_corrupt_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            bad = Path(tmp) / "triage_config.json"
            bad.write_text("{not valid json", encoding="utf-8")
            with mock.patch.object(runner, "_config_file", return_value=str(bad)):
                with self.assertRaises(SystemExit):
                    runner.config_protected()

    def test_config_protected_loads_valid_holds_and_parked(self):
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "triage_config.json"
            cfg.write_text(json.dumps({"wildcard_holds": [10], "drafts_parked": [20]}), encoding="utf-8")
            with mock.patch.object(runner, "_config_file", return_value=str(cfg)):
                self.assertEqual(runner.config_protected(), {10, 20})

    def test_decide_returns_string_extra_when_young(self):
        with mock.patch.object(runner, "config_protected", return_value=set()):
            act, ev, extra = runner.decide(_make_pr(age_days=1))
            self.assertEqual(act, "skip")
            self.assertEqual(ev, [])
            self.assertIsInstance(extra, str)

    def test_negative_max_exits_2(self):
        with self.assertRaises(SystemExit) as cm:
            runner.main(["--dry", "--max", "-1"])
        self.assertEqual(cm.exception.code, 2)

    def test_label_only_skips_closes_even_with_execute(self):
        with tempfile.TemporaryDirectory() as tmp:
            survey = Path(tmp) / "survey.json"
            survey.write_text(json.dumps([_make_pr(number=500)]), encoding="utf-8")
            log_file = Path(tmp) / "triage.log"
            rest_mock = mock.MagicMock()
            with mock.patch.object(runner, "TOKEN", "tok"),                  mock.patch.object(runner, "LOG", str(log_file)),                  mock.patch.object(runner, "config_protected", return_value=set()),                  mock.patch.object(runner, "rest", rest_mock):
                runner.main(["--execute", "--label-only", "--survey", str(survey)])
            rest_mock.assert_not_called()
            entry = json.loads(log_file.read_text(encoding="utf-8").strip())
            self.assertTrue(entry["label_only"])
            self.assertEqual(entry["closes"], [])

    def test_live_protected_label_blocks_close_on_stale_snapshot(self):
        with tempfile.TemporaryDirectory() as tmp:
            survey = Path(tmp) / "survey.json"
            survey.write_text(json.dumps([_make_pr(number=501)]), encoding="utf-8")
            log_file = Path(tmp) / "triage.log"
            calls = []

            def fake_rest(path, method="GET", body=None):
                calls.append((method, path))
                if method == "GET" and path.endswith("/issues/501"):
                    return 200, {"state": "open", "labels": [{"name": "triage:keep"}]}
                raise AssertionError(f"Unexpected write call: {method} {path}")

            with mock.patch.object(runner, "TOKEN", "tok"),                  mock.patch.object(runner, "LOG", str(log_file)),                  mock.patch.object(runner, "config_protected", return_value=set()),                  mock.patch.object(runner, "rest", side_effect=fake_rest):
                runner.main(["--execute", "--survey", str(survey)])
            self.assertEqual(calls, [("GET", f"/repos/{runner.REPO}/issues/501")])
            entry = json.loads(log_file.read_text(encoding="utf-8").strip())
            self.assertEqual(entry["closes"][0]["skipped"], "live-protected")


if __name__ == "__main__":
    unittest.main()
