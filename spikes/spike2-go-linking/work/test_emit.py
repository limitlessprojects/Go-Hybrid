#!/usr/bin/env python3
"""Unit tests for spikes/spike2-go-linking/work/emit.py."""
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import emit  # noqa: E402


class Spike2EmitTests(unittest.TestCase):
    def test_valid_emit_writes_go_file(self):
        with tempfile.TemporaryDirectory() as td:
            out_go = Path(td) / "out.go"
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = emit.cli(["src/prog.hy", str(out_go), "demo"])
            self.assertEqual(rc, 0)
            content = out_go.read_text(encoding="utf-8")
            self.assertIn("//line src/prog.hy:1:1\npackage demo\n", content)

    def test_rejects_line_directive_injection_in_hy_path(self):
        with tempfile.TemporaryDirectory() as td:
            out_go = Path(td) / "out.go"
            for bad in ("a.hy\nfunc Evil(){}", "a.hy\r\n", "a:1:2.hy", ""):
                with self.assertRaises(ValueError):
                    emit.emit(bad, str(out_go), "main")
            self.assertFalse(out_go.exists())

    def test_rejects_illegal_go_package_names(self):
        with tempfile.TemporaryDirectory() as td:
            out_go = Path(td) / "out.go"
            for bad_pkg in ("_", "func", "package", "123bad", "main\nfunc X(){}", ""):
                with self.assertRaises(ValueError):
                    emit.emit("prog.hy", str(out_go), bad_pkg)

    def test_cli_rejects_bad_arity_and_flags(self):
        err = io.StringIO()
        with redirect_stderr(err):
            self.assertEqual(emit.cli([]), 2)
            self.assertEqual(emit.cli(["only_one"]), 2)
            self.assertEqual(emit.cli(["a", "b", "c", "d"]), 2)
            self.assertEqual(emit.cli(["--help", "b"]), 2)


if __name__ == "__main__":
    unittest.main()
