#!/usr/bin/env python3
"""Regression tests for worker/script.py URL/SHA validation and summary parsing."""
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

WORKER_PATH = Path(__file__).resolve().parent.parent / "worker" / "script.py"
spec = importlib.util.spec_from_file_location("worker_script", WORKER_PATH)
ws = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ws)


class WorkerScriptSecurityTests(unittest.TestCase):
    def test_validate_repo_accepts_default_and_https(self):
        self.assertEqual(ws.validate_repo(None), ws.DEFAULT_REPO)
        self.assertEqual(ws.validate_repo(""), ws.DEFAULT_REPO)
        self.assertEqual(
            ws.validate_repo("https://github.com/limitlessprojects/Go-Hybrid.git"),
            "https://github.com/limitlessprojects/Go-Hybrid.git",
        )

    def test_validate_repo_rejects_ext_file_http_and_creds(self):
        for bad in (
            "ext::sh -c id",
            "file:///etc/passwd",
            "http://github.com/limitlessprojects/Go-Hybrid.git",
            "ssh://git@github.com/limitlessprojects/Go-Hybrid.git",
            "https://user:pass@github.com/limitlessprojects/Go-Hybrid.git",
            "https://github.com/a/b.git --upload-pack=evil",
            "--upload-pack=evil",
        ):
            with self.subTest(repo=bad):
                with self.assertRaises(ValueError):
                    ws.validate_repo(bad)

    def test_validate_sha_rejects_traversal_and_flags(self):
        self.assertEqual(ws.validate_sha(None), "HEAD")
        self.assertEqual(ws.validate_sha("abcdef123456"), "abcdef123456")
        for bad in ("-b", ".hidden", "main..evil", "a/b", "sha;id"):
            with self.subTest(sha=bad):
                with self.assertRaises(ValueError):
                    ws.validate_sha(bad)

    def test_format_summary_tolerates_null_steps_and_non_numeric_durations(self):
        with tempfile.TemporaryDirectory() as tmp:
            sp = Path(tmp) / "summary.json"
            sp.write_text(json.dumps({
                "job": "j1",
                "ok": True,
                "wall_clock_s": "not-a-number",
                "steps": None,
            }), encoding="utf-8")
            s, lines = ws.format_summary(str(sp))
            self.assertTrue(s["ok"])
            self.assertIn("wall=0s", lines[0])

    def test_format_summary_handles_bad_step_duration(self):
        with tempfile.TemporaryDirectory() as tmp:
            sp = Path(tmp) / "summary.json"
            sp.write_text(json.dumps({
                "job": "j2",
                "ok": True,
                "wall_clock_s": 12.4,
                "steps": [{"kind": "test", "name": "unit", "exit": 0, "dur_s": "N/A"}],
            }), encoding="utf-8")
            s, lines = ws.format_summary(str(sp))
            self.assertEqual(len(lines), 2)
            self.assertIn("0.0s", lines[1])

    def test_format_summary_rejects_non_object(self):
        with tempfile.TemporaryDirectory() as tmp:
            sp = Path(tmp) / "summary.json"
            sp.write_text("[]", encoding="utf-8")
            with self.assertRaises(ValueError):
                ws.format_summary(str(sp))


if __name__ == "__main__":
    unittest.main()
