"""Tests for tools/escape_sites.py (stdlib only, no network)."""
import importlib.util
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("escape_sites.py")
SPEC = importlib.util.spec_from_file_location("escape_sites", SCRIPT)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)
REPO_ROOT = SCRIPT.parent.parent


class EscapeSitesTests(unittest.TestCase):
    def test_m1_kill_criteria_preserved(self):
        ex = (REPO_ROOT / "examples/06-http-server/program.hy").read_text(encoding="utf-8")
        self.assertEqual(MOD.find_escape_sites(ex), [])
        corpus = (REPO_ROOT / "tests/checker-corpus/10-a5-http-handler-capture.hy").read_text(encoding="utf-8")
        self.assertEqual(len(MOD.find_escape_sites(corpus)), 1)

    def test_field_assignment_not_misreported_as_outer_capture(self):
        src = """
fn main() {
    mux.handle("/x", fn(req Request) {
        req.Header = "ok"
    })
}
"""
        self.assertEqual(MOD.find_escape_sites(src), [])

    def test_closure_param_and_local_reassignment_excluded(self):
        src = """
fn main() {
    mux.handle("/x", fn(x int) {
        x = x + 1
        y := 0
        y = 2
    })
}
"""
        self.assertEqual(MOD.find_escape_sites(src), [])

    def test_compound_assignment_operators_detected(self):
        src = """
fn main() {
    total := 1
    mux.handle("/x", fn() {
        total *= 2
    })
}
"""
        triples = MOD.find_escape_sites(src)
        self.assertEqual(len(triples), 1)
        self.assertEqual(triples[0]["capture"], "total")
        self.assertEqual(triples[0]["foreign_call"], "mux.handle")

    def test_closure_with_return_type_detected(self):
        src = """
fn main() {
    hits := 0
    http.register("/x", fn(x int) int {
        hits++
        return hits
    })
}
"""
        triples = MOD.find_escape_sites(src)
        self.assertEqual(len(triples), 1)
        self.assertEqual(triples[0]["capture"], "hits")
        self.assertEqual(triples[0]["foreign_call"], "http.register")


if __name__ == "__main__":
    unittest.main()
