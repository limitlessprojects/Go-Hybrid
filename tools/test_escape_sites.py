"""Regression tests for tools/escape_sites.py (issue #5319).

Covers the four fixed defect families plus the two M1 kill criteria:
  1. Closures with return-type annotations or whitespace before `(`
  2. Compound-assignment, field, and index writes
  3. Closure parameters / closure-local bindings are NOT captures
  4. Chained qualified callees and unreadable input files
"""
import contextlib
import importlib.util
import io
from pathlib import Path
import sys
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location(
    "escape_sites", Path(__file__).with_name("escape_sites.py")
)
escape_sites = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(escape_sites)

REPO_ROOT = Path(__file__).resolve().parent.parent


def captures(src):
    return sorted(t["capture"] for t in escape_sites.find_escape_sites(src))


def foreign_calls(src):
    return sorted({t["foreign_call"] for t in escape_sites.find_escape_sites(src)})


class TypedAndSpacedClosureTests(unittest.TestCase):
    def test_return_type_annotation_closure_is_scanned(self):
        src = (
            'mux.handle("/pay", fn(w http.ResponseWriter) error {\n'
            "    count += 1\n"
            "    return nil\n"
            "})"
        )
        triples = escape_sites.find_escape_sites(src)
        self.assertEqual([t["capture"] for t in triples], ["count"])
        self.assertEqual(triples[0]["foreign_call"], "mux.handle")

    def test_multi_return_tuple_annotation_closure_is_scanned(self):
        src = (
            'mux.handle("/calc", fn(x int) (int, error) {\n'
            "    total += x\n"
            "    return x, nil\n"
            "})"
        )
        self.assertEqual(captures(src), ["total"])

    def test_arrow_annotation_closure_is_scanned(self):
        src = (
            'mux.handle("/calc", fn(x int) -> int {\n'
            "    total += x\n"
            "    return x\n"
            "})"
        )
        self.assertEqual(captures(src), ["total"])

    def test_whitespace_between_fn_and_paren_is_allowed(self):
        src = (
            'mux.handle("/pay", fn (w http.ResponseWriter) {\n'
            "    count += 1\n"
            "})"
        )
        self.assertEqual(captures(src), ["count"])


class CompoundFieldIndexWriteTests(unittest.TestCase):
    def test_compound_operators_are_detected(self):
        src = (
            'mux.handle("/op", fn() {\n'
            "    total *= 2\n"
            "    flags |= 1\n"
            "    acc -= 3\n"
            "    n /= 2\n"
            "    v %= 5\n"
            "    b &= 7\n"
            "    c ^= 2\n"
            "    d <<= 1\n"
            "    e >>= 1\n"
            "})"
        )
        self.assertEqual(
            captures(src), ["acc", "b", "c", "d", "e", "flags", "n", "total", "v"]
        )

    def test_field_write_attributes_to_root_binding(self):
        src = (
            'mux.handle("/op", fn() {\n'
            "    state.count = 5\n"
            "})"
        )
        triples = escape_sites.find_escape_sites(src)
        self.assertEqual([t["capture"] for t in triples], ["state"])

    def test_index_write_attributes_to_root_binding(self):
        src = (
            'mux.handle("/op", fn() {\n'
            "    buf[0] = 9\n"
            "})"
        )
        triples = escape_sites.find_escape_sites(src)
        self.assertEqual([t["capture"] for t in triples], ["buf"])


class ParamLocalFalsePositiveTests(unittest.TestCase):
    def test_param_and_local_writes_are_not_captures(self):
        src = (
            'mux.handle("/ok", fn(acc int) {\n'
            "    acc = acc + 1\n"
            "    local := 0\n"
            "    local += 1\n"
            "})"
        )
        self.assertEqual(escape_sites.find_escape_sites(src), [])

    def test_outermost_qualified_call_wins(self):
        src = (
            'mux.handle("/ping", http.handler(fn() {\n'
            "    count += 1\n"
            "}))"
        )
        self.assertEqual(foreign_calls(src), ["mux.handle"])


class ChainedCalleeAndCliTests(unittest.TestCase):
    def test_chained_qualified_callee_is_reported(self):
        src = (
            'srv.mux().handle("/x", fn() {\n'
            "    count += 1\n"
            "})"
        )
        triples = escape_sites.find_escape_sites(src)
        self.assertEqual([t["capture"] for t in triples], ["count"])
        self.assertEqual(triples[0]["foreign_call"], "srv.mux().handle")

    def test_missing_file_exits_cleanly_with_code_2(self):
        with tempfile.TemporaryDirectory() as td:
            missing = str(Path(td) / "nope.hy")
            stderr_buf = io.StringIO()
            old_argv = sys.argv
            sys.argv = [sys.argv[0], missing]
            try:
                with contextlib.redirect_stderr(stderr_buf):
                    with self.assertRaises(SystemExit) as cm:
                        escape_sites.main()
            finally:
                sys.argv = old_argv
            self.assertEqual(cm.exception.code, 2)
            self.assertIn("Error reading", stderr_buf.getvalue())


class KillCriteriaTests(unittest.TestCase):
    def test_http_server_example_yields_zero_triples(self):
        src = (REPO_ROOT / "examples/06-http-server/program.hy").read_text()
        self.assertEqual(escape_sites.find_escape_sites(src), [])

    def test_a5_corpus_fixture_yields_exactly_one_triple(self):
        src = (REPO_ROOT / "tests/checker-corpus/10-a5-http-handler-capture.hy").read_text()
        triples = escape_sites.find_escape_sites(src)
        self.assertEqual(len(triples), 1)
        self.assertEqual(triples[0]["capture"], "hits")
        self.assertEqual(triples[0]["foreign_call"], "mux.handle")


if __name__ == "__main__":
    unittest.main()
