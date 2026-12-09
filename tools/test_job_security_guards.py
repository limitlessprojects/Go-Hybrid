"""Offline regression tests for tools/job.py URL/workflow/slug security guards."""
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import job


class JobSecurityGuardTests(unittest.TestCase):
    def test_actions_dispatch_rejects_workflow_path_traversal(self):
        for bad in ("../../pulls/1#", "heavy?x=1", "a/b", "..", ""):
            with self.assertRaises(SystemExit) as cm:
                job.actions_dispatch(bad, "abcdef1", "job1", 1, 1)
            self.assertEqual(cm.exception.code, 2, f"workflow={bad!r}")

    def test_actions_dispatch_rejects_invalid_sha_and_jobname(self):
        with self.assertRaises(SystemExit) as cm:
            job.actions_dispatch("heavy", "not-a-sha!", "job1", 1, 1)
        self.assertEqual(cm.exception.code, 2)
        with self.assertRaises(SystemExit) as cm:
            job.actions_dispatch("heavy", "abcdef1234", "bad job", 1, 1)
        self.assertEqual(cm.exception.code, 2)

    def test_actions_fetch_rejects_unsafe_url_schemes(self):
        for bad_url in ("file:///etc/passwd", "http://api.github.com/a", "ftp://example.com/a", None):
            with tempfile.TemporaryDirectory() as td:
                payload = {"artifacts": [{"name": "a1", "archive_download_url": bad_url, "size_in_bytes": 1}]}
                with mock.patch.object(job, "gh_token", return_value="tok"),                      mock.patch.object(job, "gh_api", return_value=payload),                      mock.patch.object(job.urllib.request, "urlopen") as mock_open:
                    rc = job.actions_fetch(123, td)
                self.assertEqual(rc, 1, f"url={bad_url!r}")
                mock_open.assert_not_called()

    def test_actions_fetch_rejects_symlink_destination(self):
        with tempfile.TemporaryDirectory() as td:
            res = Path(td, "result")
            res.mkdir()
            outside = Path(td, "outside.txt")
            outside.write_text("keep", encoding="utf-8")
            os.symlink(str(outside), str(res / "a1.zip"))
            payload = {"artifacts": [{"name": "a1", "archive_download_url": "https://api.github.com/repos/o/r/actions/artifacts/1/zip", "size_in_bytes": 4}]}
            with mock.patch.object(job, "gh_token", return_value="tok"),                  mock.patch.object(job, "gh_api", return_value=payload),                  mock.patch.object(job.urllib.request, "urlopen") as mock_open:
                rc = job.actions_fetch(123, td)
            self.assertEqual(rc, 1)
            mock_open.assert_not_called()
            self.assertEqual(outside.read_text(encoding="utf-8"), "keep")

    def test_kaggle_status_rejects_flag_like_slug(self):
        with self.assertRaises(SystemExit) as cm:
            job.kaggle_status("--help")
        self.assertEqual(cm.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
