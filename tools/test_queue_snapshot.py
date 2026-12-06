"""Exercise snapshot publication with offline GraphQL pagination fixtures."""
import contextlib
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).with_name("queue_snapshot.py")
PREVIOUS = b'[ {"number": 999, "verified": true} ]\n'


def pr(number):
    return {
        "number": number, "title": "Offline contribution", "isDraft": False,
        "createdAt": "2026-11-01T00:00:00Z", "updatedAt": "2026-11-02T00:00:00Z",
        "author": {"login": "fixture"}, "mergeable": "UNKNOWN",
        "mergeStateStatus": "UNKNOWN", "labels": {"nodes": []},
        "comments": {"totalCount": 0},
        "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "PENDING"}}}]},
    }


def page(numbers, *, more=False):
    return {"data": {"repository": {"pullRequests": {
        "nodes": [pr(number) for number in numbers],
        "pageInfo": {"hasNextPage": more, "endCursor": "next-page" if more else None},
    }}}}


class SnapshotPublicationTests(unittest.TestCase):
    def run_snapshot(self, responses, *, previous=PREVIOUS):
        replies = iter(responses)
        cursors = []

        def offline_urlopen(request, timeout):
            self.assertEqual(request.full_url, "https://api.github.com/graphql")
            self.assertEqual(request.get_method(), "POST")
            cursors.append(json.loads(request.data)["variables"]["cursor"])
            return io.BytesIO(json.dumps(next(replies)).encode("utf-8"))

        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "snapshot.json"
            if previous is not None:
                output.write_bytes(previous)
            stdout, stderr = io.StringIO(), io.StringIO()
            exit_code = None
            with patch.dict(os.environ, {"GH_TOKEN": "offline-fixture", "SURVEY_OUT": str(output)}), \
                    patch("urllib.request.urlopen", side_effect=offline_urlopen), \
                    patch("time.sleep"), contextlib.redirect_stdout(stdout), \
                    contextlib.redirect_stderr(stderr):
                try:
                    runpy.run_path(str(SCRIPT), run_name="__main__")
                except SystemExit as error:
                    exit_code = error.code
            content = output.read_bytes() if output.exists() else None
            return exit_code, content, cursors, stdout.getvalue(), stderr.getvalue()

    def assert_query_failed(self, result, previous=PREVIOUS):
        code, content, _, stdout, stderr = result
        self.assertIsNotNone(code, "GraphQL errors must make the collector fail")
        self.assertNotEqual(code, 0)
        self.assertEqual(content, previous, "Do not publish an incomplete snapshot")
        self.assertIn("GraphQL", str(code) + stdout + stderr)
        self.assertNotIn("saved ->", stdout)

    def test_first_page_error_preserves_previous_snapshot(self):
        self.assert_query_failed(self.run_snapshot([
            {"errors": [{"message": "resource limit exceeded"}], "data": None},
        ]))

    def test_later_page_error_preserves_previous_snapshot(self):
        result = self.run_snapshot([
            page([1], more=True),
            {"errors": [{"message": "query could not be completed"}], "data": None},
        ])
        self.assert_query_failed(result)
        self.assertEqual(result[2], [None, "next-page"])

    def test_partial_data_with_errors_is_not_a_complete_snapshot(self):
        partial = page([1])
        partial["errors"] = [{"message": "some fields could not be resolved"}]
        self.assert_query_failed(self.run_snapshot([partial]))

    def test_error_does_not_create_a_snapshot_if_none_existed(self):
        self.assert_query_failed(self.run_snapshot([
            {"errors": [{"message": "query failed"}]},
        ], previous=None), previous=None)

    def test_complete_pagination_replaces_previous_snapshot(self):
        code, content, cursors, stdout, _ = self.run_snapshot([
            page([1], more=True), page([2]),
        ])
        self.assertIsNone(code)
        self.assertEqual([item["number"] for item in json.loads(content)], [1, 2])
        self.assertEqual(cursors, [None, "next-page"])
        self.assertIn("saved ->", stdout)

    def test_valid_empty_queue_can_replace_previous_snapshot(self):
        code, content, _, _, _ = self.run_snapshot([page([])])
        self.assertIsNone(code)
        self.assertEqual(json.loads(content), [])

    def test_empty_errors_array_does_not_reject_successful_query(self):
        response = page([1])
        response["errors"] = []
        code, content, _, _, _ = self.run_snapshot([response])
        self.assertIsNone(code)
        self.assertEqual([item["number"] for item in json.loads(content)], [1])

    def test_cli_exits_nonzero_and_preserves_snapshot_on_later_query_error(self):
        responses = json.dumps([
            page([1], more=True), {"errors": [{"message": "query failed"}], "data": None},
        ])
        driver = f"""
import io, json, runpy, sys
from unittest.mock import patch
responses = iter(json.loads({responses!r}))
def offline_urlopen(request, timeout):
    assert request.full_url == "https://api.github.com/graphql"
    return io.BytesIO(json.dumps(next(responses)).encode("utf-8"))
with patch("urllib.request.urlopen", side_effect=offline_urlopen), patch("time.sleep"):
    runpy.run_path(sys.argv[1], run_name="__main__")
"""
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "snapshot.json"
            output.write_bytes(PREVIOUS)
            result = subprocess.run(
                [sys.executable, "-c", driver, str(SCRIPT)],
                env={**os.environ, "GH_TOKEN": "offline-fixture", "SURVEY_OUT": str(output)},
                capture_output=True, text=True, timeout=20,
            )
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            self.assertIn("GraphQL", result.stderr)
            self.assertEqual(output.read_bytes(), PREVIOUS)
            self.assertNotIn("saved ->", result.stdout)


if __name__ == "__main__":
    unittest.main()
