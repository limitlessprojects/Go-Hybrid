"""Tests for tools/queue_snapshot.py (stdlib only, no network)."""
import importlib.util
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).with_name("queue_snapshot.py")
SPEC = importlib.util.spec_from_file_location("queue_snapshot", SCRIPT)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


class QueueSnapshotTests(unittest.TestCase):
    def test_classify_rest_mergeable_preserves_unknown_for_null(self):
        self.assertEqual(MOD.classify_rest_mergeable(True), "MERGEABLE")
        self.assertEqual(MOD.classify_rest_mergeable(False), "CONFLICTING")
        self.assertEqual(MOD.classify_rest_mergeable(None), "UNKNOWN")

    def test_parse_rate_limit_wait_handles_numeric_http_date_and_garbage(self):
        self.assertEqual(MOD.parse_rate_limit_wait({"Retry-After": "15"}), 17)
        self.assertEqual(MOD.parse_rate_limit_wait({"Retry-After": "not-a-number"}), 120)
        self.assertEqual(MOD.parse_rate_limit_wait({"X-RateLimit-Reset": "bad"}), 120)
        self.assertEqual(MOD.parse_rate_limit_wait({"X-RateLimit-Reset": "1100"}, now_ts=1000), 102)
        self.assertEqual(MOD.parse_rate_limit_wait({"Retry-After": "99999"}), 600)

    def test_save_snapshot_allows_bare_filename_without_dirname(self):
        orig = os.getcwd()
        with tempfile.TemporaryDirectory() as td:
            try:
                os.chdir(td)
                MOD.save_snapshot("snapshot.json", [{"number": 1}])
                data = json.loads((Path(td) / "snapshot.json").read_text(encoding="utf-8"))
                self.assertEqual(data, [{"number": 1}])
            finally:
                os.chdir(orig)

    def test_graphql_error_exits_nonzero_instead_of_writing_truncated_snapshot(self):
        with tempfile.TemporaryDirectory() as td:
            out = str(Path(td) / "out.json")
            with patch.dict(os.environ, {"GH_TOKEN": "tok", "SURVEY_OUT": out}):
                with patch.object(MOD, "gql", return_value={"errors": [{"message": "boom"}]}):
                    with self.assertRaises(SystemExit) as cm:
                        MOD.main()
            self.assertEqual(cm.exception.code, 1)
            self.assertFalse(Path(out).exists())


if __name__ == "__main__":
    unittest.main()
