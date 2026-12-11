"""Offline regression tests for tools/queue_snapshot.py."""
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import queue_snapshot


class QueueSnapshotTests(unittest.TestCase):
    def test_rest_mergeable_null_stays_unknown(self):
        node = {"mergeable": "UNKNOWN", "mergeStateStatus": "UNKNOWN"}
        queue_snapshot.apply_rest_mergeability(node, {"mergeable": None, "mergeable_state": "unknown"})
        self.assertEqual(node["mergeable"], "UNKNOWN")
        self.assertEqual(node["mergeStateStatus"], "UNKNOWN")

        queue_snapshot.apply_rest_mergeability(node, {"mergeable": True, "mergeable_state": "clean"})
        self.assertEqual(node["mergeable"], "MERGEABLE")
        self.assertEqual(node["mergeStateStatus"], "CLEAN")

        queue_snapshot.apply_rest_mergeability(node, {"mergeable": False, "mergeable_state": "dirty"})
        self.assertEqual(node["mergeable"], "CONFLICTING")
        self.assertEqual(node["mergeStateStatus"], "DIRTY")

    def test_graphql_errors_fail_closed_without_clobbering_snapshot(self):
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "queue_snapshot.json")
            sentinel = [{"number": 999}]
            with open(out, "w", encoding="utf-8") as f:
                json.dump(sentinel, f)

            rc = queue_snapshot.main(
                gql_fn=lambda q, v: {"errors": [{"message": "API rate limit exceeded"}]},
                rest_fetch_fn=lambda n: {},
                out_path=out,
                sleep_fn=lambda s: None,
            )
            self.assertEqual(rc, 1)
            with open(out, encoding="utf-8") as f:
                self.assertEqual(json.load(f), sentinel)

    def test_bare_relative_output_filename_writes_atomically(self):
        with tempfile.TemporaryDirectory() as td:
            old_cwd = os.getcwd()
            os.chdir(td)
            try:
                sample_pr = {
                    "number": 42,
                    "title": "demo",
                    "createdAt": "2026-12-01T00:00:00Z",
                    "updatedAt": "2026-12-02T00:00:00Z",
                    "isDraft": False,
                    "author": {"login": "alice"},
                    "mergeable": "UNKNOWN",
                    "mergeStateStatus": "UNKNOWN",
                    "labels": {"nodes": []},
                    "comments": {"totalCount": 0},
                    "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "SUCCESS"}}}]},
                }
                rc = queue_snapshot.main(
                    gql_fn=lambda q, v: {
                        "data": {"repository": {"pullRequests": {
                            "pageInfo": {"hasNextPage": False, "endCursor": None},
                            "nodes": [sample_pr],
                        }}}
                    },
                    rest_fetch_fn=lambda n: {"mergeable": None, "mergeable_state": "unknown"},
                    out_path="snapshot.json",
                    sleep_fn=lambda s: None,
                )
                self.assertEqual(rc, 0)
                data = json.loads(Path(td, "snapshot.json").read_text(encoding="utf-8"))
                self.assertEqual(len(data), 1)
                self.assertEqual(data[0]["mergeable"], "UNKNOWN")
            finally:
                os.chdir(old_cwd)


if __name__ == "__main__":
    unittest.main()
