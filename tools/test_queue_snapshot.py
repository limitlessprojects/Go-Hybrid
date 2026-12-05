"""Offline regressions for #4906: SURVEY_OUT may be a bare filename.

The script historically called os.makedirs(os.path.dirname(OUT)) with the
empty string that os.path.dirname() returns for a bare filename.  These
tests run the real script against a mocked GraphQL response, so no token or
network access is needed.
"""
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

EMPTY_PAGE = {
    "data": {
        "repository": {
            "pullRequests": {
                "nodes": [],
                "pageInfo": {"hasNextPage": False, "endCursor": None},
            }
        }
    }
}


class _Response:
    def __init__(self, payload):
        self._payload = json.dumps(payload).encode()

    def read(self):
        return self._payload

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


class QueueSnapshotOutputPathTests(unittest.TestCase):
    def run_snapshot(self, out):
        calls = []

        def fake_urlopen(req, timeout=None):
            calls.append(req.full_url)
            self.assertEqual(req.full_url, "https://api.github.com/graphql")
            return _Response(EMPTY_PAGE)

        with tempfile.TemporaryDirectory() as tmp:
            previous = os.getcwd()
            os.chdir(tmp)
            try:
                with patch.dict(os.environ, {"GH_TOKEN": "offline", "SURVEY_OUT": out}), \
                     patch("urllib.request.urlopen", fake_urlopen), \
                     contextlib.redirect_stdout(io.StringIO()):
                    runpy.run_path(str(SCRIPT), run_name="__main__")
            finally:
                os.chdir(previous)

            destination = Path(out) if os.path.isabs(out) else Path(tmp) / out
            self.assertTrue(destination.is_file(), destination)
            self.assertEqual(json.loads(destination.read_text()), [])
            self.assertEqual(len(calls), 1)
            return destination

    def test_bare_filename_writes_in_current_directory(self):
        path = self.run_snapshot("snapshot.json")
        self.assertEqual(path.name, "snapshot.json")

    def test_nested_relative_path_creates_parent(self):
        path = self.run_snapshot("reports/snapshot.json")
        self.assertEqual(path.parent.name, "reports")

    def test_absolute_path_is_preserved(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = str(Path(tmp) / "absolute.json")
            path = self.run_snapshot(out)
            self.assertEqual(path, Path(out))


if __name__ == "__main__":
    unittest.main()