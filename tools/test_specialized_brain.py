#!/usr/bin/env python3
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import tools.specialized_brain as sb


class SpecializedBrainHardeningTests(unittest.TestCase):
    def test_safe_repo_path_blocks_traversal_absolute_and_root(self):
        for bad in ("", ".", "../outside.txt", "../../etc/passwd", "/tmp/outside.txt"):
            with self.assertRaises(ValueError):
                sb._safe_repo_path(bad)
        with self.assertRaises(ValueError):
            sb.apply_candidate({"edits": [], "new_files": [("../escaped.hy", "x")]})
        with self.assertRaises(ValueError):
            sb.diff_of("../escaped.hy", "x")

    def test_propose_validates_round_no_before_writing_repro_and_strips_expected(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            smoke_dir = root / "compiler" / "target" / "author-stage"
            trace_dir = root / "target" / "author-brain-trace"
            with patch.object(sb, "ROOT", root), \
                 patch.object(sb, "SMOKE_DIR", smoke_dir), \
                 patch.object(sb, "BRAIN_TRACE", trace_dir):
                for bad_round in (0, 99, True, False):
                    res = sb.propose(1234, bad_round, "fn main() {}", "  HYB-E6001  ", "")
                    self.assertIn("descent exhausted", res)
                    self.assertFalse((smoke_dir / "repro.hy").exists())

    def test_revert_tree_raises_on_git_failure(self):
        bad = subprocess.CompletedProcess(["git"], 1, stdout="", stderr="checkout failed")
        with patch.object(sb, "sh", return_value=bad):
            with self.assertRaises(RuntimeError):
                sb.revert_tree()

    def test_propose_handles_smoke_timeout_and_empty_diffs_cleanly(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            smoke_dir = root / "compiler" / "target" / "author-stage"
            trace_dir = root / "target" / "author-brain-trace"
            (root / "a.txt").write_text("hello\n", encoding="utf-8")
            fake_mod = type("FakeMod", (), {
                "candidates": staticmethod(lambda: [{
                    "name": "c1",
                    "edits": [("a.txt", "hello", "hello")],
                    "new_files": [],
                    "rationale": "r",
                }])
            })
            with patch.object(sb, "ROOT", root), \
                 patch.object(sb, "SMOKE_DIR", smoke_dir), \
                 patch.object(sb, "BRAIN_TRACE", trace_dir), \
                 patch("importlib.import_module", return_value=fake_mod), \
                 patch.object(sb, "revert_tree") as mock_rev, \
                 patch.object(sb, "smoke", side_effect=subprocess.TimeoutExpired(["hyb"], 10)):
                res = sb.propose(999, 1, "fn main() {}", "HYB-E6001", "")
                self.assertIn("TimeoutExpired", res)
                self.assertNotIn("```diff", res)
                mock_rev.assert_called_once()

            with patch.object(sb, "ROOT", root), \
                 patch.object(sb, "SMOKE_DIR", smoke_dir), \
                 patch.object(sb, "BRAIN_TRACE", trace_dir), \
                 patch("importlib.import_module", return_value=fake_mod), \
                 patch.object(sb, "revert_tree") as mock_rev2, \
                 patch.object(sb, "head", return_value="hello\n"), \
                 patch.object(sb, "smoke", return_value=(True, "")):
                res2 = sb.propose(999, 1, "fn main() {}", "HYB-E6001", "")
                self.assertIn("empty diff", res2)
                self.assertNotIn("```diff", res2)
                mock_rev2.assert_called_once()

    def test_diff_of_short_circuits_equal_and_marks_missing_trailing_newline(self):
        with patch.object(sb, "head", return_value="same\n"):
            self.assertEqual(sb.diff_of("tools/specialized_brain.py", "same\n"), "")
        with patch.object(sb, "head", return_value="a"):
            d = sb.diff_of("tools/specialized_brain.py", "b")
            self.assertIn("\\ No newline at end of file", d)


if __name__ == "__main__":
    unittest.main()
