"""Offline tests for label pagination in the PR queue survey."""
from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).with_name("queue_snapshot.py")


def connection(nodes, cursor=None):
    return {"nodes": nodes, "pageInfo": {"hasNextPage": cursor is not None, "endCursor": cursor}}


def labels(names, cursor=None):
    return connection([{"name": name} for name in names], cursor)


def pr(number, first_labels):
    return {
        "number": number, "createdAt": "2026-01-01T00:00:00Z",
        "updatedAt": "2026-01-01T00:00:00Z", "isDraft": False,
        "mergeable": "UNKNOWN", "mergeStateStatus": "UNKNOWN",
        "labels": first_labels,
        "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "SUCCESS"}}}]},
    }


class SnapshotLabelTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.output = Path(tmp.name) / "queue.json"
        self.rest_calls = []
        self.queries = []

    def survey(self, pages, more_labels):
        def respond(request, timeout):
            if request.full_url.endswith("/graphql"):
                payload = json.loads(request.data)
                variables = payload["variables"]
                self.queries.append((payload["query"], variables))
                if "number" in variables:
                    result = more_labels[(variables["number"], variables["cursor"])]
                    if result is None:
                        result = {"data": {"repository": {"pullRequest": None}}}
                    elif "errors" not in result:
                        result = {"data": {"repository": {"pullRequest": {"labels": result}}}}
                else:
                    page = pages[variables["cursor"]]
                    result = {"data": {"repository": {"pullRequests": page}}}
            else:
                self.rest_calls.append(request.full_url)
                result = {"mergeable": True, "mergeable_state": "clean"}
            return io.BytesIO(json.dumps(result).encode())

        with patch.dict(os.environ, GH_TOKEN="offline", SURVEY_OUT=str(self.output)), \
                patch("urllib.request.urlopen", side_effect=respond), \
                patch("time.sleep"), redirect_stdout(io.StringIO()):
            runpy.run_path(str(SCRIPT), run_name="__main__")

    def test_all_labels_reach_both_snapshot_fields_and_the_protection_filter(self):
        first = [f"label-{i}" for i in range(20)]
        second = ["triage:keep"] + [f"label-{i}" for i in range(21, 120)]
        pages = {
            None: connection([pr(7, labels(first, "labels-a"))], "next-pr"),
            "next-pr": connection([pr(9, labels([]))]),
        }
        self.survey(pages, {
            (7, "labels-a"): labels(second, "labels-b"),
            (7, "labels-b"): labels(["last-label"]),
        })
        records = json.loads(self.output.read_text())
        self.assertEqual([p["number"] for p in records], [7, 9])
        expected = first + second + ["last-label"]
        self.assertEqual(records[0]["_labels"], expected)
        self.assertEqual(records[0]["labels"], {"nodes": [{"name": v} for v in expected]})
        self.assertEqual(records[1]["_labels"], [])
        self.assertEqual([url.rsplit("/", 1)[-1] for url in self.rest_calls], ["9"])
        self.assertEqual(len(self.queries), 4)
        for query, _ in self.queries:
            label_selection = " ".join(query.split("labels(", 1)[1].split())
            self.assertIn("pageInfo { hasNextPage endCursor }", label_selection)

    def test_label_page_error_preserves_previous_survey(self):
        self.output.write_bytes(b'[{"number":42}]\n')
        with self.assertRaises(SystemExit):
            self.survey({None: connection([pr(7, labels(["first"], "more"))])}, {
                (7, "more"): {"errors": [{"message": "unavailable"}]},
            })
        self.assertEqual(self.output.read_bytes(), b'[{"number":42}]\n')
        self.assertEqual(self.rest_calls, [])

    def test_invalid_continuation_never_publishes_a_partial_survey(self):
        for bad_cursor in (None, "more"):
            with self.subTest(cursor=bad_cursor):
                invalid = {"nodes": [], "pageInfo": {"hasNextPage": True, "endCursor": bad_cursor}}
                with self.assertRaises(SystemExit):
                    self.survey({None: connection([pr(7, labels(["first"], "more"))])}, {
                        (7, "more"): invalid,
                    })
                self.assertFalse(self.output.exists())

    def test_pr_disappearing_between_pages_keeps_the_previous_snapshot(self):
        self.output.write_bytes(b"[]\n")
        with self.assertRaisesRegex(SystemExit, "PR #7"):
            self.survey({None: connection([pr(7, labels(["first"], "more"))])},
                        {(7, "more"): None})
        self.assertEqual(self.output.read_bytes(), b"[]\n")


if __name__ == "__main__":
    unittest.main()
