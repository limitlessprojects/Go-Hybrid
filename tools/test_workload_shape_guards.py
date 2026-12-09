"""Offline regression tests for benchmarks/workloads/shape.py symlink and template guards."""
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "benchmarks" / "workloads"))
import shape


class WorkloadShapeGuardTests(unittest.TestCase):
    def test_check_rejects_symlink_even_with_matching_content(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td, "workloads")
            (root / "go").mkdir(parents=True)
            outside = Path(td, "outside.go")
            expected = shape.FILES["go/main.go"]
            outside.write_text(expected, encoding="utf-8")
            os.symlink(str(outside), str(root / "go" / "main.go"))
            with mock.patch.object(shape, "ROOT", root):
                self.assertFalse(shape._matches_expected(root / "go" / "main.go", expected))

    def test_write_mode_refuses_symlink_overwrite(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td, "workloads")
            (root / "go").mkdir(parents=True)
            outside = Path(td, "victim.go")
            outside.write_text("ORIGINAL", encoding="utf-8")
            os.symlink(str(outside), str(root / "go" / "main.go"))
            with mock.patch.object(shape, "ROOT", root),                  mock.patch.object(sys, "argv", ["shape.py"]):
                rc = shape.main()
            self.assertEqual(rc, 1)
            self.assertEqual(outside.read_text(encoding="utf-8"), "ORIGINAL")

    def test_render_rejects_unexpanded_placeholder_and_invalid_bounds(self):
        with self.assertRaises(ValueError):
            shape.render("hello @UNKNOWN_TOKEN@")
        with mock.patch.object(shape, "WINDOWS", 0):
            with self.assertRaises(ValueError):
                shape.render("@WINDOWS@")


if __name__ == "__main__":
    unittest.main()
