#!/usr/bin/env python3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import tools.escape_sites as es

REPO = Path(__file__).resolve().parent.parent


class EscapeSitesTests(unittest.TestCase):
    def test_return_type_and_whitespace_before_paren(self):
        src1 = 'mux.handle("/pay", fn(w http.ResponseWriter) error {\n    count += 1\n    return nil\n})'
        src2 = 'mux.handle("/pay", fn (w http.ResponseWriter) {\n    count += 1\n})'
        src3 = 'mux.handle("/pay", fn(x int) (int, error) {\n    count += 1\n    return x, nil\n})'
        src4 = 'mux.handle("/pay", fn(x int) -> int {\n    count += 1\n    return x\n})'
        for src in (src1, src2, src3, src4):
            triples = es.find_escape_sites(src)
            self.assertEqual([t["capture"] for t in triples], ["count"])
            self.assertEqual(triples[0]["foreign_call"], "mux.handle")

    def test_compound_ops_and_field_index_writes(self):
        src = (
            'mux.handle("/op", fn() {\n'
            '    total *= 2\n'
            '    flags |= 1\n'
            '    mask &= 0xff\n'
            '    bits <<= 2\n'
            '    state.count = 5\n'
            '    buf[0] = 9\n'
            '})'
        )
        triples = es.find_escape_sites(src)
        self.assertEqual(
            [t["capture"] for t in triples],
            ["bits", "buf", "flags", "mask", "state", "total"],
        )

    def test_params_and_locals_not_reported_as_captures(self):
        src = (
            'mux.handle("/ok", fn(acc int, mut n int) {\n'
            '    acc = acc + 1\n'
            '    n++\n'
            '    local := 0\n'
            '    local += 1\n'
            '    var tmp int = 1\n'
            '    tmp *= 3\n'
            '    let mut cur = 0\n'
            '    cur += 2\n'
            '})'
        )
        self.assertEqual(es.find_escape_sites(src), [])

    def test_chained_qualified_callee(self):
        src = 'srv.mux().handle("/x", fn() {\n    count += 1\n})'
        triples = es.find_escape_sites(src)
        self.assertEqual(len(triples), 1)
        self.assertEqual(triples[0]["capture"], "count")
        self.assertEqual(triples[0]["foreign_call"], "srv.mux().handle")

    def test_kill_criteria_repo_files(self):
        clean_src = (REPO / "examples/06-http-server/program.hy").read_text(encoding="utf-8")
        self.assertEqual(len(es.find_escape_sites(clean_src)), 0)
        cap_src = (REPO / "tests/checker-corpus/10-a5-http-handler-capture.hy").read_text(encoding="utf-8")
        self.assertEqual(len(es.find_escape_sites(cap_src)), 1)

    def test_cli_exits_2_on_missing_or_non_utf8_file(self):
        r1 = subprocess.run([sys.executable, str(REPO / "tools/escape_sites.py"), "/nonexistent/nope.hy"],
                            capture_output=True, text=True)
        self.assertEqual(r1.returncode, 2)
        self.assertIn("ERROR:", r1.stderr)
        with tempfile.TemporaryDirectory() as td:
            bad = Path(td) / "bad.hy"
            bad.write_bytes(b"\xff\xfe")
            r2 = subprocess.run([sys.executable, str(REPO / "tools/escape_sites.py"), str(bad)],
                                capture_output=True, text=True)
            self.assertEqual(r2.returncode, 2)
            self.assertIn("ERROR:", r2.stderr)


if __name__ == "__main__":
    unittest.main()
