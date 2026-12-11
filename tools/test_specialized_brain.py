"""Regression tests for tools/specialized_brain.py (issue #5322).

Covers the four fixed defect families:
  1. Path traversal / absolute / '.' paths escaping the repo root
  2. propose() validating round_no before any workspace mutation,
     whitespace-normalized expected, revert_tree() error propagation
  3. smoke() TimeoutExpired / OSError handled inside propose()
  4. diff_of() no-op short-circuit and missing-trailing-newline markers
"""
import importlib.util
import contextlib
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location(
    "specialized_brain", Path(__file__).with_name("specialized_brain.py")
)
brain = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(brain)


class SafeRepoPathTests(unittest.TestCase):
    def test_rejects_parent_escape(self):
        with self.assertRaises(ValueError):
            brain._safe_repo_path("../escaped_new.hy")

    def test_rejects_absolute_path(self):
        with self.assertRaises(ValueError):
            brain._safe_repo_path("/tmp/outside_file.txt")

    def test_rejects_dot_and_empty(self):
        for bad in (".", ""):
            with self.assertRaises(ValueError):
                brain._safe_repo_path(bad)

    def test_accepts_nested_repo_relative_path(self):
        p = brain._safe_repo_path("compiler/target/author-stage/repro.hy")
        root = brain.ROOT.resolve()
        p.relative_to(root)  # inside ROOT, no escape


class ApplyCandidateTraversalTests(unittest.TestCase):
    def test_parent_escape_edit_rejected(self):
        with tempfile.TemporaryDirectory() as td:
            with patch.object(brain, "ROOT", Path(td)):
                with self.assertRaises(ValueError):
                    brain.apply_candidate(
                        {"edits": [("../escaped.hy", "a", "b")], "new_files": {},
                         "name": "x", "rationale": "r"}
                    )

    def test_outside_new_file_rejected(self):
        with tempfile.TemporaryDirectory() as td:
            with patch.object(brain, "ROOT", Path(td)):
                with self.assertRaises(ValueError):
                    brain.apply_candidate(
                        {"edits": [], "new_files": [("../../etc/passwd", "pwn")],
                         "name": "x", "rationale": "r"}
                    )

    def test_inside_write_succeeds_and_is_utf8(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "sub").mkdir()
            with patch.object(brain, "ROOT", root):
                brain.apply_candidate(
                    {"edits": [], "new_files": [("sub/inside.hy", "fn main() {}")],
                     "name": "x", "rationale": "r"}
                )
            self.assertTrue((root / "sub" / "inside.hy").exists())


class DiffOfTests(unittest.TestCase):
    def test_no_op_diff_is_empty(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "f.hy").write_text("same\n")
            with patch.object(brain, "ROOT", root), \
                 patch.object(brain, "head", lambda p: "same\n"):
                self.assertEqual(brain.diff_of("f.hy", "same\n"), "")

    def test_missing_trailing_newline_emits_marker(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            with patch.object(brain, "ROOT", root), \
                 patch.object(brain, "head", lambda p: "old content"):
                d = brain.diff_of("g.hy", "old content\nnew line")
        self.assertIn("\\ No newline at end of file", d)

    def test_real_diff_content(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            with patch.object(brain, "ROOT", root), \
                 patch.object(brain, "head", lambda p: "a\nb\n"):
                d = brain.diff_of("h.hy", "a\nc\n")
        self.assertIn("-b", d)
        self.assertIn("+c", d)


class ProposeGuardTests(unittest.TestCase):
    def _propose(self, round_no, expected="case", repro="fn main() {}"):
        return brain.propose(905, round_no, repro, expected, "")

    def test_out_of_range_round_leaves_no_workspace_mutation(self):
        with tempfile.TemporaryDirectory() as td:
            smoke = Path(td) / "smoke"
            with patch.object(brain, "ROOT", Path(td)), \
                 patch.object(brain, "SMOKE_DIR", smoke), \
                 patch.object(brain, "BRAIN_TRACE", Path(td) / "trace"), \
                 patch.object(brain, "FAMILIES", {"case": "test_specialized_brain_fam"}), \
                 patch.object(brain, "ISSUE_FAMILY_HINTS", {}):
                out = self._propose(99)
        self.assertIn("descent exhausted", out)
        self.assertFalse(smoke.exists())

    def test_bool_round_no_is_not_an_int_round(self):
        with tempfile.TemporaryDirectory() as td:
            smoke = Path(td) / "smoke"
            with patch.object(brain, "ROOT", Path(td)), \
                 patch.object(brain, "SMOKE_DIR", smoke), \
                 patch.object(brain, "BRAIN_TRACE", Path(td) / "trace"), \
                 patch.object(brain, "FAMILIES", {"case": "test_specialized_brain_fam"}), \
                 patch.object(brain, "ISSUE_FAMILY_HINTS", {}):
                out = self._propose(True)
        self.assertIn("descent exhausted", out)

    def test_zero_and_negative_rounds_rejected(self):
        with tempfile.TemporaryDirectory() as td:
            smoke = Path(td) / "smoke"
            with patch.object(brain, "ROOT", Path(td)), \
                 patch.object(brain, "SMOKE_DIR", smoke), \
                 patch.object(brain, "BRAIN_TRACE", Path(td) / "trace"), \
                 patch.object(brain, "FAMILIES", {"case": "test_specialized_brain_fam"}), \
                 patch.object(brain, "ISSUE_FAMILY_HINTS", {}):
                self.assertIn("descent exhausted", self._propose(0))
                self.assertIn("descent exhausted", self._propose(-1))

    def test_whitespace_padded_expected_is_normalized(self):
        seen = {}
        def fake_smoke(repro_rel, expected, rust_tests):
            seen["expected"] = expected
            return True, "OK"
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "compiler" / "target" / "author-stage").mkdir(parents=True)
            with patch.object(brain, "ROOT", root), \
                 patch.object(brain, "SMOKE_DIR", root / "smoke"), \
                 patch.object(brain, "BRAIN_TRACE", root / "trace"), \
                 patch.object(brain, "FAMILIES", {"case": "test_specialized_brain_fam"}), \
                 patch.object(brain, "ISSUE_FAMILY_HINTS", {}), \
                 patch.object(brain, "smoke", fake_smoke), \
                 patch.object(brain, "revert_tree", lambda: None):
                out = self._propose(1, expected="  case  ")
        self.assertEqual(seen.get("expected"), "case")
        self.assertIsNotNone(out)

    def test_smoke_timeout_is_handled(self):
        def boom(repro_rel, expected, rust_tests):
            raise subprocess.TimeoutExpired(cmd="hy", timeout=5)
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "compiler" / "target" / "author-stage").mkdir(parents=True)
            with patch.object(brain, "ROOT", root), \
                 patch.object(brain, "SMOKE_DIR", root / "smoke"), \
                 patch.object(brain, "BRAIN_TRACE", root / "trace"), \
                 patch.object(brain, "FAMILIES", {"case": "test_specialized_brain_fam"}), \
                 patch.object(brain, "ISSUE_FAMILY_HINTS", {}), \
                 patch.object(brain, "smoke", boom), \
                 patch.object(brain, "revert_tree", lambda: None):
                out = self._propose(1)
        self.assertIn("smoke subprocess error", out)

    def test_smoke_oserror_is_handled(self):
        def boom(repro_rel, expected, rust_tests):
            raise OSError("spawn failed")
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "compiler" / "target" / "author-stage").mkdir(parents=True)
            with patch.object(brain, "ROOT", root), \
                 patch.object(brain, "SMOKE_DIR", root / "smoke"), \
                 patch.object(brain, "BRAIN_TRACE", root / "trace"), \
                 patch.object(brain, "FAMILIES", {"case": "test_specialized_brain_fam"}), \
                 patch.object(brain, "ISSUE_FAMILY_HINTS", {}), \
                 patch.object(brain, "smoke", boom), \
                 patch.object(brain, "revert_tree", lambda: None):
                out = self._propose(1)
        self.assertIn("smoke subprocess error", out)

    def test_empty_diffs_fail_closed(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "compiler" / "target" / "author-stage").mkdir(parents=True)
            with patch.object(brain, "ROOT", root), \
                 patch.object(brain, "SMOKE_DIR", root / "smoke"), \
                 patch.object(brain, "BRAIN_TRACE", root / "trace"), \
                 patch.object(brain, "FAMILIES", {"case": "test_specialized_brain_fam"}), \
                 patch.object(brain, "ISSUE_FAMILY_HINTS", {}), \
                 patch.object(brain, "smoke", lambda r, e, t: (True, "")), \
                 patch.object(brain, "diff_of", lambda p, c: ""), \
                 patch.object(brain, "revert_tree", lambda: None):
                out = self._propose(1)
        self.assertIn("empty diff", out)


class RevertTreeErrorTests(unittest.TestCase):
    def test_revert_tree_raises_on_git_failure(self):
        calls = {"n": 0}
        def fake_sh(cmd, timeout=None):
            calls["n"] += 1
            return subprocess.CompletedProcess(cmd, 1, "", "boom")
        with patch.object(brain, "sh", fake_sh):
            with self.assertRaises(RuntimeError):
                brain.revert_tree()


if __name__ == "__main__":
    unittest.main()
