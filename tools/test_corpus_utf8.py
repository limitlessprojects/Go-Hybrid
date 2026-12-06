"""Real-pipe regressions for checker output encoding (no Hybrid binary needed)."""

import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


HARNESS = Path(__file__).with_name("corpus_harness.py")
SPEC = importlib.util.spec_from_file_location("corpus_utf8_harness", HARNESS)
HARNESS_MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HARNESS_MOD)
REAL_RUN = subprocess.run


class CheckerUtf8Tests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.checker = self.root / "checker.py"
        # Emit exact bytes, independently of the child's own locale.
        self.checker.write_text(
            "import json, sys\n"
            "case = sys.argv[2]\n"
            "if case.endswith('invalid-stdout.hy'):\n"
            "    sys.stdout.buffer.write(b'\\xff')\n"
            "elif case.endswith('error.hy'):\n"
            "    sys.stderr.buffer.write('checker: \\u9519'.encode('utf-8'))\n"
            "    raise SystemExit(2)\n"
            "else:\n"
            "    value = {'summary': {'verdict': 'accept', 'errors': 0, 'warnings': 0},\n"
            "             'diagnostics': [{'severity': 'note', 'message': '\\u9519'}]}\n"
            "    if case.endswith('ascii.hy'):\n"
            "        value['diagnostics'][0]['message'] = 'plain note'\n"
            "    sys.stdout.buffer.write(json.dumps(value, ensure_ascii=False).encode('utf-8'))\n"
            "    if case.endswith('invalid-stderr.hy'):\n"
            "        sys.stderr.buffer.write(b'\\xff')\n",
            encoding="utf-8",
        )

    def run_with_legacy_locale(self, command, **kwargs):
        # Keep real OS pipes/decoding. Select the legacy fallback on every host
        # so Linux CI also exercises the Windows cp936 failure, without changing
        # global locale or mocking the checker's output/CompletedProcess.
        if kwargs.get("text") or kwargs.get("universal_newlines"):
            kwargs.setdefault("encoding", "cp936")
        return REAL_RUN(
            [sys.executable, str(self.checker), *command[1:]], **kwargs
        )

    def run_case(self, name):
        with patch.object(HARNESS_MOD.subprocess, "run", self.run_with_legacy_locale):
            return HARNESS_MOD.run_checker(str(self.checker), name)

    def test_utf8_note_survives_non_utf8_locale(self):
        summary, diagnostics = self.run_case("valid.hy")
        self.assertEqual(summary["verdict"], "accept")
        self.assertEqual(diagnostics[0]["message"], "\u9519")

    def test_ascii_output_keeps_the_existing_contract(self):
        summary, diagnostics = self.run_case("ascii.hy")
        self.assertEqual(summary["verdict"], "accept")
        self.assertEqual(diagnostics[0]["message"], "plain note")

    def test_utf8_stderr_preserves_checker_failure_detail(self):
        with self.assertRaisesRegex(RuntimeError, "checker: \u9519"):
            self.run_case("error.hy")

    def test_invalid_utf8_stdout_is_a_reportable_failure(self):
        with self.assertRaisesRegex(RuntimeError, "UTF-8"):
            self.run_case("invalid-stdout.hy")

    def test_invalid_utf8_stderr_is_a_reportable_failure(self):
        with self.assertRaisesRegex(RuntimeError, "UTF-8"):
            self.run_case("invalid-stderr.hy")

    def test_invalid_output_does_not_skip_the_next_fixture(self):
        corpus = self.root / "corpus"
        corpus.mkdir()
        for name in ("01-invalid-stdout.hy", "02-valid.hy"):
            (corpus / name).write_text(
                "// EXPECTED-VERDICT: ACCEPT\nfn main() {}\n", encoding="utf-8"
            )
        output = io.StringIO()
        with patch.object(sys, "argv", [
            str(HARNESS), "--bin", str(self.checker), "--corpus", str(corpus)
        ]), patch.object(HARNESS_MOD.subprocess, "run", self.run_with_legacy_locale), \
                contextlib.redirect_stdout(output):
            status = HARNESS_MOD.main()
        self.assertEqual(status, 1)
        text = output.getvalue()
        self.assertIn("harness-error", text)
        self.assertIn("02-valid.hy", text)
        self.assertIn("verdict agreement: 1/2", text)


class ReportEncodingTests(unittest.TestCase):
    def run_report(self, name, verdict, encoding="cp1252"):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            fixture = f"// EXPECTED-VERDICT: {verdict}\n" if verdict else ""
            (root / name).write_text(fixture, encoding="utf-8")
            # The harness runs Python as the checker, with this file as its
            # script. The envelope is ASCII JSON containing a Unicode note.
            payload = {
                "summary": {"verdict": "accept"},
                "diagnostics": [{"severity": "note", "code": "NOTE", "message": "café 東京"}],
            }
            (root / "check").write_text(
                f"print({json.dumps(payload)!r})\n",
                encoding="ascii",
            )
            return subprocess.run(
                [sys.executable, str(HARNESS), "--corpus", ".", "--bin",
                 sys.executable, "--verbose"],
                cwd=root,
                env=dict(os.environ, PYTHONIOENCODING=encoding),
                capture_output=True,
                timeout=10,
            )

    def test_agreeing_fixture_reports_unicode_name_on_legacy_pipe(self):
        run = self.run_report("01-東京.hy", "ACCEPT")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn(rb"01-\u6771\u4eac.hy", run.stdout)
        self.assertIn(b"verdict agreement: 1/1", run.stdout)

    def test_mismatch_reports_verbose_diagnostics_on_legacy_pipe(self):
        run = self.run_report("01-café.hy", "REJECT A1c")
        self.assertEqual(run.returncode, 1, run.stderr)
        self.assertIn("note[NOTE] café \\u6771\\u4eac".encode("cp1252"), run.stdout)
        self.assertIn(b"verdict agreement: 0/1", run.stdout)
        self.assertEqual(run.stderr, b"")

    def test_unregistered_fixture_keeps_usage_exit_on_legacy_pipe(self):
        run = self.run_report("01-東京.hy", None)
        self.assertEqual(run.returncode, 2, run.stderr)
        self.assertIn(rb"SKIP (no EXPECTED-VERDICT): 01-\u6771\u4eac.hy", run.stdout)
        self.assertIn(b"no registered EXPECTED-VERDICT cases", run.stderr)

    def test_utf8_pipe_keeps_literal_unicode(self):
        run = self.run_report("01-東京.hy", "ACCEPT", encoding="utf-8")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("01-東京.hy".encode("utf-8"), run.stdout)


if __name__ == "__main__":
    unittest.main()
