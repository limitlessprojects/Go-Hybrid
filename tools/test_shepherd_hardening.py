#!/usr/bin/env python3
"""Offline hardening unit tests for tools/shepherd.py."""
import sys
import unittest
from datetime import datetime, timezone
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import shepherd as sh  # noqa: E402


class _FakeGh:
    repo = "owner/repo"

    def __init__(self, status, data):
        self._status = status
        self._data = data

    def req(self, method, path, body=None):
        return self._status, self._data


class ShepherdHardeningTests(unittest.TestCase):
    def test_has_label_fails_closed_on_404_or_non_list(self):
        with self.assertRaises(RuntimeError):
            sh._has_label(_FakeGh(404, None), 10, "bot:verified")
        with self.assertRaises(RuntimeError):
            sh._has_label(_FakeGh(200, {"error": "bad"}), 10, "bot:verified")

    def test_label_age_days_picks_max_timestamp_and_fails_closed_on_404(self):
        now = datetime(2026, 12, 9, 12, 0, tzinfo=timezone.utc)
        events = [
            {"event": "labeled", "label": {"name": "bot:dup-of:#1"}, "created_at": "2026-12-08T12:00:00Z"},
            {"event": "labeled", "label": {"name": "bot:dup-of:#1"}, "created_at": "2026-12-01T12:00:00Z"},
        ]
        age = sh._label_age_days(_FakeGh(200, events), 10, "bot:dup-of:#1", now)
        self.assertAlmostEqual(age, 1.0, places=3)
        with self.assertRaises(RuntimeError):
            sh._label_age_days(_FakeGh(404, None), 10, "bot:dup-of:#1", now)

    def test_docs_resolve_rejects_invalid_docs_side(self):
        fake_status = SimpleNamespace(stdout="UU PLAN.md\n")
        with patch.object(sh, "load_cfg", return_value={"owned_docs": ["PLAN.md"]}), \
                patch.object(sh.subprocess, "run", return_value=fake_status):
            with self.assertRaises(ValueError):
                sh.cmd_docs_resolve(SimpleNamespace(docs_side="force"))


if __name__ == "__main__":
    unittest.main()
