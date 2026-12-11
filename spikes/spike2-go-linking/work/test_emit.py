#!/usr/bin/env python3
"""Unit tests for spikes/spike2-go-linking/work/emit.py."""
import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("emit.py")
SPEC = importlib.util.spec_from_file_location("spike2_emit", SCRIPT)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


class Spike2EmitTests(unittest.TestCase):
    def test_emits_valid_go_with_line_directives(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "out.go"
            MOD.emit("src/app.hy", str(out), "hybridpkg")
            text = out.read_text(encoding="utf-8")
        self.assertIn("//line src/app.hy:1:1\npackage hybridpkg\n", text)
        self.assertIn("//line src/app.hy:9:1\nfunc Greet(", text)

    def test_rejects_newline_and_nul_injection_in_hy_path(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "out.go"
            for bad in ("", "   ", "a.hy\npackage evil", "a.hy\rpackage evil", "a.hy\x00b"):
                with self.subTest(bad=bad):
                    with self.assertRaises(ValueError):
                        MOD.emit(bad, str(out), "main")
                    self.assertFalse(out.exists())

    def test_rejects_invalid_or_keyword_pkg_names(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "out.go"
            for bad in ("", "123pkg", "main; panic(1)", "foo-bar", "func", "package", "main\nimport"):
                with self.subTest(bad=bad):
                    with self.assertRaises(ValueError):
                        MOD.emit("app.hy", str(out), bad)
                    self.assertFalse(out.exists())

    def test_cli_missing_args_exits_2(self):
        res = subprocess.run([sys.executable, str(SCRIPT)], capture_output=True, text=True, timeout=15)
        self.assertEqual(res.returncode, 2)
        self.assertIn("usage:", res.stderr)

    def test_cli_invalid_pkg_exits_1(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "out.go"
            res = subprocess.run(
                [sys.executable, str(SCRIPT), "app.hy", str(out), "func"],
                capture_output=True, text=True, timeout=15,
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("invalid Go package identifier", res.stderr)
            self.assertFalse(out.exists())

    def test_cli_default_pkg_is_main(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "out.go"
            res = subprocess.run(
                [sys.executable, str(SCRIPT), "app.hy", str(out)],
                capture_output=True, text=True, timeout=15,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn("package main\n", out.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
