#!/usr/bin/env python3
"""Regression unit tests for tools/escape_sites.py."""

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

from escape_sites import find_escape_sites  # noqa: E402


class TestEscapeSites(unittest.TestCase):
    def test_m1_kill_criteria_files(self) -> None:
        http_src = (ROOT / "examples/06-http-server/program.hy").read_text(encoding="utf-8")
        self.assertEqual(find_escape_sites(http_src), [])

        corpus_src = (ROOT / "tests/checker-corpus/10-a5-http-handler-capture.hy").read_text(encoding="utf-8")
        triples = find_escape_sites(corpus_src)
        self.assertEqual(len(triples), 1)
        self.assertEqual(triples[0]["capture"], "hits")

    def test_typed_return_closures_detected(self) -> None:
        src = '''
        mux.handle("/a", fn(w Writer) error {
            count++
            return nil
        })
        mux.handle("/b", fn() (int, error) {
            total = 42
            return total, nil
        })
        mux.handle("/c", fn () -> int {
            hits += 1
            return hits
        })
        '''
        triples = find_escape_sites(src)
        captures = [t["capture"] for t in triples]
        self.assertEqual(captures, ["count", "total", "hits"])

    def test_compound_and_bitwise_assignments_detected(self) -> None:
        src = '''
        pkg.register(fn() {
            scale *= 2
            mask |= 1
            shift <<= 3
            cleared &^= 4
        })
        '''
        triples = find_escape_sites(src)
        self.assertEqual({t["capture"] for t in triples}, {"scale", "mask", "shift", "cleared"})

    def test_field_and_index_writes_attribute_root_capture(self) -> None:
        src = '''
        mux.handle("/mut", fn() {
            state.count = 1
            buf[0] += 5
            nested.items[i].val++
        })
        '''
        triples = find_escape_sites(src)
        captures = {t["capture"] for t in triples}
        self.assertEqual(captures, {"state", "buf", "nested"})
        self.assertNotIn("count", captures)
        self.assertNotIn("val", captures)

    def test_local_define_and_comparisons_not_reported(self) -> None:
        src = '''
        mux.handle("/ok", fn() {
            local := 1
            if local == 1 && local != 2 && local <= 3 && local >= 0 {
                return
            }
        })
        '''
        self.assertEqual(find_escape_sites(src), [])


if __name__ == "__main__":
    unittest.main()
