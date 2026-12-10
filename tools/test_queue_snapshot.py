import json
import os
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path

from tools import queue_snapshot as qs


class QueueSnapshotHardeningTests(unittest.TestCase):
    def test_classify_mergeable_preserves_unknown_for_null(self):
        self.assertEqual(qs.classify_mergeable(True), "MERGEABLE")
        self.assertEqual(qs.classify_mergeable(False), "CONFLICTING")
        self.assertEqual(qs.classify_mergeable(None), "UNKNOWN")

    def test_fetch_all_prs_fails_closed_on_graphql_errors(self):
        calls = 0

        def fake_gql(query, variables):
            nonlocal calls
            calls += 1
            if calls == 1:
                return {
                    "data": {
                        "repository": {
                            "pullRequests": {
                                "pageInfo": {"hasNextPage": True, "endCursor": "c1"},
                                "nodes": [{"number": 1}],
                            }
                        }
                    }
                }
            return {"errors": [{"message": "API rate limit exceeded"}]}

        with self.assertRaises(SystemExit):
            qs.fetch_all_prs(gql_fn=fake_gql, sleep_fn=lambda _: None)

    def test_save_snapshot_handles_bare_filename_without_parent_dir(self):
        with tempfile.TemporaryDirectory() as tmp:
            old_cwd = os.getcwd()
            try:
                os.chdir(tmp)
                qs.save_snapshot([{"number": 42}], "queue_snapshot.json")
                data = json.loads((Path(tmp) / "queue_snapshot.json").read_text(encoding="utf-8"))
                self.assertEqual(data, [{"number": 42}])
            finally:
                os.chdir(old_cwd)

    def test_normalize_pr_handles_null_commits_and_labels(self):
        now = datetime(2026, 12, 9, 12, 0, tzinfo=timezone.utc)
        pr = {
            "number": 7,
            "createdAt": "2026-12-07T12:00:00Z",
            "updatedAt": "2026-12-08T12:00:00Z",
            "commits": None,
            "labels": None,
        }
        out = qs.normalize_pr(pr, now=now)
        self.assertEqual(out["_age_days"], 2.0)
        self.assertEqual(out["_idle_days"], 1.0)
        self.assertEqual(out["_ci_rollup"], "NONE")
        self.assertEqual(out["_labels"], [])

    def test_normalize_pr_extracts_rollup_and_labels(self):
        now = datetime(2026, 12, 9, 12, 0, tzinfo=timezone.utc)
        pr = {
            "number": 8,
            "createdAt": "2026-12-09T00:00:00Z",
            "updatedAt": "2026-12-09T06:00:00Z",
            "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "SUCCESS"}}}]},
            "labels": {"nodes": [{"name": "triage:keep"}, None]},
        }
        out = qs.normalize_pr(pr, now=now)
        self.assertEqual(out["_ci_rollup"], "SUCCESS")
        self.assertEqual(out["_labels"], ["triage:keep"])


if __name__ == "__main__":
    unittest.main()
