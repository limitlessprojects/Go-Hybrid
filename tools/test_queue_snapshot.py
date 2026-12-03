"""Exercise the queue survey entry point with offline GitHub responses."""
import contextlib
import io
import json
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).with_name("queue_snapshot.py")


def page(numbers, next_cursor=None):
    nodes = [{
        "number": number, "title": f"PR {number}", "isDraft": False,
        "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-01T00:00:00Z",
        "labels": {"nodes": []}, "commits": {"nodes": []}, "mergeable": "UNKNOWN",
    } for number in numbers]
    return {"data": {"repository": {"pullRequests": {
        "nodes": nodes,
        "pageInfo": {"hasNextPage": next_cursor is not None, "endCursor": next_cursor},
    }}}}


class QueueSnapshotTests(unittest.TestCase):
    def survey(self, path, responses):
        with patch.dict(os.environ, GH_TOKEN="offline", SURVEY_OUT=str(path)), \
             patch("urllib.request.urlopen", side_effect=[
                 io.BytesIO(json.dumps(response).encode()) for response in responses
             ]) as requests, patch("time.sleep"), contextlib.redirect_stdout(io.StringIO()):
            runpy.run_path(str(SCRIPT), run_name="__main__")
            return [json.loads(call.args[0].data)["variables"]["cursor"]
                    for call in requests.call_args_list]

    def test_first_page_error_leaves_no_snapshot(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "queue.json"
            with self.assertRaisesRegex(SystemExit, "GraphQL.*offline error"):
                self.survey(path, [{"errors": [{"message": "offline error"}]}])
            self.assertFalse(path.exists())

    def test_partial_data_on_later_page_preserves_previous_snapshot(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "queue.json"
            previous = b'[{"number": 42}]\n'
            path.write_bytes(previous)
            partial = dict(page([2]), errors=[{"message": "offline error"}])
            with self.assertRaisesRegex(SystemExit, "GraphQL.*offline error"):
                self.survey(path, [page([1], "next"), partial])
            self.assertEqual(path.read_bytes(), previous)

    def test_complete_surveys_publish_all_rows_including_an_empty_queue(self):
        for numbers in ([], [1, 2]):
            with self.subTest(numbers=numbers), tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "queue.json"
                path.write_text("[{}]", encoding="utf-8")
                responses = [page([1], "next"), page([2])] if numbers else [page([])]
                cursors = self.survey(path, responses)
                self.assertEqual(cursors, [None, "next"] if numbers else [None])
                self.assertEqual([pr["number"] for pr in json.loads(path.read_bytes())], numbers)
