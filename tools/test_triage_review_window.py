"""Run the triage CLI offline at the boundaries of its review windows."""
from contextlib import redirect_stdout
from datetime import datetime, timedelta, timezone
import importlib.util
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location(
    "pr_triage_runner", Path(__file__).with_name("pr_triage_runner.py"))
RUNNER = importlib.util.module_from_spec(SPEC)
with patch.dict(os.environ, GH_TOKEN="offline"):
    SPEC.loader.exec_module(RUNNER)

NOW = datetime(2026, 11, 30, 12, tzinfo=timezone.utc)


class FixedClock(datetime):
    @classmethod
    def now(cls, tz=None):
        return NOW.astimezone(tz) if tz else NOW.replace(tzinfo=None)


def record(number, age, *, idle=None, ci="FAILURE", mergeable="MERGEABLE"):
    return {
        "number": number, "title": "Fixture", "mergeable": mergeable,
        "createdAt": (NOW - age).isoformat(),
        "updatedAt": (NOW - (age if idle is None else idle)).isoformat(),
        "_age_days": 999, "_idle_days": 999, "_labels": [],
        "_ci_rollup": ci, "_suite_concls": {}, "mergeStateStatus": "CLEAN",
    }


class TriageReviewWindowTests(unittest.TestCase):
    def dry_run(self, records, *, cap=40, min_age=5, conflict_idle=10):
        def read_only(path, method="GET", body=None):
            self.assertEqual(method, "GET")
            if path.endswith("/events?per_page=100"):
                return 200, [{"event": "labeled"}]
            self.assertIn(path.rsplit("/", 1)[-1], {str(p["number"]) for p in records})
            return 200, {"state": "open"}

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            survey, log = root / "survey.json", root / "runner.log"
            survey.write_text(json.dumps(records))
            args = ["pr_triage_runner", "--dry", "--survey", str(survey), "--max", str(cap)]
            with patch.object(sys, "argv", args), patch.object(RUNNER, "datetime", FixedClock), \
                    patch.object(RUNNER, "rest", side_effect=read_only), \
                    patch.object(RUNNER, "config_protected", return_value=set()), \
                    patch.multiple(RUNNER, LOG=str(log), __file__=str(root / "runner.py"),
                                   MIN_AGE=min_age, CONFLICT_IDLE=conflict_idle), \
                    redirect_stdout(io.StringIO()) as output:
                RUNNER.main()
            self.output = output.getvalue()
            self.land_candidates = json.loads((root / "land_candidates.json").read_text())
            return [c["number"] for c in json.loads(log.read_text())["closes"]]

    def test_minimum_age_is_inclusive_only_at_the_actual_cutoff(self):
        cutoff = timedelta(days=5)
        second = timedelta(seconds=1)
        rows = [record(1, cutoff - second), record(2, cutoff), record(3, cutoff + second)]
        self.assertEqual(self.dry_run(rows), [3, 2])

    def test_conflict_idle_is_inclusive_only_at_the_actual_cutoff(self):
        cutoff = timedelta(days=10)
        second = timedelta(seconds=1)
        rows = [record(i, timedelta(days=20), idle=idle, ci="PENDING", mergeable="CONFLICTING")
                for i, idle in enumerate([cutoff - second, cutoff, cutoff + second], 1)]
        self.assertEqual(self.dry_run(rows), [2, 3])

    def test_configured_fractional_windows_use_their_exact_values(self):
        age = timedelta(days=5.125)
        idle = timedelta(days=2.375)
        # Rounding 5.125 down to 5.1 can also keep an eligible PR waiting.
        rows = [record(1, age, idle=idle, ci="PENDING", mergeable="CONFLICTING")]
        self.assertEqual(self.dry_run(rows, min_age=5.125, conflict_idle=2.375), [1])

    def test_batch_cap_selects_oldest_between_display_rounding_points(self):
        age = timedelta(days=7)
        rows = [record(1, age), record(2, age + timedelta(minutes=30))]
        self.assertEqual(self.dry_run(rows, cap=1), [2])

    def test_reports_still_show_rounded_days(self):
        rows = [record(1, timedelta(days=6.28125)), record(2, timedelta(days=8.03125), ci="SUCCESS")]
        self.assertEqual(self.dry_run(rows), [1])
        self.assertIn("age=6.3d idle=6.3d", self.output)
        self.assertEqual(self.land_candidates[0]["age_days"], 8.0)


if __name__ == "__main__":
    unittest.main()
