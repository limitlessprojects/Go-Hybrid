#!/usr/bin/env python3
"""Regression tests for corpus_harness.py filesystem and UTF-8 error handling."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HARNESS = str(Path(__file__).resolve().parent / "corpus_harness.py")


class CorpusHarnessIOTests(unittest.TestCase):
    def _make_fake_bin(self, tmpdir):
        b = Path(tmpdir) / "fake_hyb"
        b.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        b.chmod(0o755)
        return str(b)

    def test_missing_corpus_dir_exits_2_without_traceback(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = self._make_fake_bin(tmp)
            missing = os.path.join(tmp, "does-not-exist")
            proc = subprocess.run(
                [sys.executable, HARNESS, "--bin", fake_bin, "--corpus", missing],
                capture_output=True, text=True,
            )
            self.assertEqual(proc.returncode, 2)
            self.assertNotIn("Traceback", proc.stderr)
            self.assertIn("corpus directory not found", proc.stderr)

    def test_hy_subdirectory_exits_2_without_traceback(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = self._make_fake_bin(tmp)
            corpus = Path(tmp) / "corpus"
            corpus.mkdir()
            (corpus / "01-bad.hy").mkdir()
            proc = subprocess.run(
                [sys.executable, HARNESS, "--bin", fake_bin, "--corpus", str(corpus)],
                capture_output=True, text=True,
            )
            self.assertEqual(proc.returncode, 2)
            self.assertNotIn("Traceback", proc.stderr)
            self.assertIn("not a regular file", proc.stderr)

    def test_non_utf8_fixture_exits_2_without_traceback(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = self._make_fake_bin(tmp)
            corpus = Path(tmp) / "corpus"
            corpus.mkdir()
            (corpus / "01-invalid-utf8.hy").write_bytes(b"\xff\xfe// EXPECTED-VERDICT: ACCEPT\n")
            proc = subprocess.run(
                [sys.executable, HARNESS, "--bin", fake_bin, "--corpus", str(corpus)],
                capture_output=True, text=True,
            )
            self.assertEqual(proc.returncode, 2)
            self.assertNotIn("Traceback", proc.stderr)
            self.assertIn("corpus error: cannot read", proc.stderr)


if __name__ == "__main__":
    unittest.main()
