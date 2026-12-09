import contextlib
import hashlib
import io
import json
import random
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import hyfuzz


class FuzzProcessTests(unittest.TestCase):
    def test_accept_and_clean_reject_are_valid(self):
        with tempfile.TemporaryDirectory() as workdir:
            for code in (0, 1):
                with self.subTest(code=code), patch.object(
                    hyfuzz.subprocess, "run",
                    return_value=subprocess.CompletedProcess([], code, "", ""),
                ):
                    self.assertEqual(
                        hyfuzz.check_one("hyb", "fn main() {}", workdir, 1),
                        (None, code == 0),
                    )

    def test_signal_crashes_and_other_abnormal_exits_fail(self):
        with tempfile.TemporaryDirectory() as workdir:
            for code in (-11, -6, -9, 2, 101, 134, 139, 137, 3221225477):
                with self.subTest(code=code), patch.object(
                    hyfuzz.subprocess, "run",
                    return_value=subprocess.CompletedProcess([], code, "", ""),
                ):
                    self.assertEqual(
                        hyfuzz.check_one("hyb", "fn main() {}", workdir, 1),
                        (f"UNEXPECTED exit={code}", False),
                    )

    def test_timeout_still_fails(self):
        with tempfile.TemporaryDirectory() as workdir, patch.object(
            hyfuzz.subprocess, "run",
            side_effect=subprocess.TimeoutExpired("hyb", 1),
        ):
            self.assertEqual(hyfuzz.check_one("hyb", "", workdir, 1), ("HANG", False))

    def test_internal_error_text_still_fails(self):
        with tempfile.TemporaryDirectory() as workdir:
            for text in hyfuzz.BAD_TEXT:
                with self.subTest(text=text), patch.object(
                    hyfuzz.subprocess, "run",
                    return_value=subprocess.CompletedProcess([], 1, "", text),
                ):
                    bad, accepted = hyfuzz.check_one("hyb", "", workdir, 1)
                    self.assertTrue(bad.startswith("ICE:"))
                    self.assertFalse(accepted)

    def test_oserror_during_check_fails(self):
        with tempfile.TemporaryDirectory() as workdir, patch.object(
            hyfuzz.subprocess, "run",
            side_effect=OSError("exec format error"),
        ):
            bad, accepted = hyfuzz.check_one("hyb", "", workdir, 1)
            self.assertTrue(bad.startswith("EXEC_ERROR:"))
            self.assertFalse(accepted)

    def test_each_case_is_run_once_and_counted_from_that_run(self):
        with tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "case.hy").write_text("fn main() {}", encoding="utf-8")
            for code in (0, 1):
                output = io.StringIO()
                with self.subTest(code=code), patch.object(sys, "argv", [
                    "hyfuzz.py", "--hyb", sys.executable, "--corpus", corpus, "--cases", "3",
                ]), patch.object(
                    hyfuzz.subprocess, "run",
                    return_value=subprocess.CompletedProcess([], code, "", ""),
                ) as run, contextlib.redirect_stdout(output):
                    hyfuzz.main()
                    self.assertEqual(run.call_count, 3)
                    self.assertIn(f"clean-accepts={3 if code == 0 else 0}", output.getvalue())
                    self.assertIn(f"clean-rejects={3 if code == 1 else 0}", output.getvalue())

    def test_real_unexpected_exit_cannot_report_success(self):
        # Python is deliberately not a checker: `python check case.hy`
        # exits 2 without a compiler panic message, on Windows and POSIX.
        with tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "case.hy").write_text("fn main() {}", encoding="utf-8")
            output = io.StringIO()
            with patch.object(sys, "argv", [
                "hyfuzz.py", "--hyb", sys.executable, "--corpus", corpus, "--cases", "1",
            ]), contextlib.redirect_stdout(output), self.assertRaises(SystemExit) as failure:
                hyfuzz.main()
            self.assertEqual(failure.exception.code, 1)
            self.assertIn("UNEXPECTED exit=2", output.getvalue())
            self.assertNotIn("all invariants held", output.getvalue())


class FuzzArtifactTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="hyfuzz-artifacts-test-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.corpus = self.root / "corpus"
        self.corpus.mkdir()
        (self.corpus / "sample.hy").write_text("fn main() {}", encoding="utf-8")
        self.source = "// full reproduction \u65e5\u672c\u8a9e\n" + "x " * 200 + "TAIL_MARKER\n"
        self.checker = self.root / "checker"
        self.checker.write_text(
            "#!" + sys.executable + "\n"
            "from pathlib import Path\nimport sys\n"
            "source = Path(sys.argv[2]).read_text(encoding='utf-8')\n"
            "sys.exit(23 if source.endswith('TAIL_MARKER\\n') else 0)\n",
            encoding="utf-8",
        )
        self.checker.chmod(0o755)
        self.destination = self.root / "failures"

    def invoke(self, destination=True, source=None):
        args = [
            "hyfuzz.py", "--hyb", str(self.checker), "--corpus", str(self.corpus),
            "--cases", "1", "--seed", "470", "--timeout", "2",
        ]
        if destination:
            args += ["--failures-dir", str(self.destination)]
        stdout, stderr = io.StringIO(), io.StringIO()
        code = 0
        with patch.object(sys, "argv", args), patch.object(
            hyfuzz, "gen_salad", return_value=self.source if source is None else source,
        ), contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            try:
                hyfuzz.main()
            except SystemExit as exc:
                code = exc.code
        return code, stdout.getvalue(), stderr.getvalue()

    def test_full_source_and_metadata_are_saved_and_replayable(self):
        code, stdout, stderr = self.invoke()
        self.assertEqual(code, 1, stdout + stderr)
        sources = list(self.destination.glob("hyfuzz-*/*.hy"))
        self.assertEqual(len(sources), 1)
        saved = sources[0]
        self.assertEqual(saved.read_text(encoding="utf-8"), self.source)
        metadata = json.loads(saved.with_suffix(".json").read_text(encoding="utf-8"))
        self.assertEqual(metadata["seed"], 470)
        self.assertEqual(metadata["case_index"], 0)
        self.assertEqual(metadata["kind"], 0)
        self.assertEqual(metadata["failure"], "UNEXPECTED exit=23")
        self.assertEqual(metadata["source_file"], saved.name)
        self.assertEqual(metadata["source_sha256"], hashlib.sha256(saved.read_bytes()).hexdigest())
        replay = subprocess.run(
            [str(self.checker), "check", str(saved)], capture_output=True, timeout=5,
        )
        self.assertEqual(replay.returncode, 23)
        self.assertIn(str(saved), stdout)

    def test_success_creates_no_output_directory(self):
        code, stdout, stderr = self.invoke(source="fn main() {}")
        self.assertEqual(code, 0, stdout + stderr)
        self.assertFalse(self.destination.exists())

    def test_repeated_seed_does_not_overwrite_existing_reproduction(self):
        self.assertEqual(self.invoke()[0], 1)
        before = {path: path.read_bytes() for path in self.destination.rglob("*") if path.is_file()}
        self.assertEqual(self.invoke()[0], 1)
        self.assertEqual(len(list(self.destination.glob("hyfuzz-*"))), 2)
        for path, data in before.items():
            self.assertEqual(path.read_bytes(), data)

    def test_output_io_error_is_visible_and_not_success(self):
        self.destination.write_text("existing user data", encoding="utf-8")
        code, stdout, stderr = self.invoke()
        self.assertEqual(code, 2, stdout + stderr)
        self.assertIn("cannot save failure artifact", stderr)
        self.assertNotIn("all invariants held", stdout)
        self.assertEqual(self.destination.read_text(encoding="utf-8"), "existing user data")

    def test_no_option_keeps_existing_failure_behavior(self):
        code, stdout, stderr = self.invoke(destination=False)
        self.assertEqual(code, 1, stdout + stderr)
        self.assertIn("UNEXPECTED exit=23", stdout)
        self.assertFalse(self.destination.exists())
class NestGenerationTests(unittest.TestCase):
    def test_branch_heavy_seed_keeps_one_deep_path(self):
        source = hyfuzz.gen_nest(random.Random(9498))
        self.assertEqual(source.count('fmt.println("deep")'), 1)
        self.assertLess(len(source), 4096)
        self.assertIn('else {', source)

    def test_all_branch_nesting_remains_linear(self):
        rng = random.Random(0)
        with patch.object(rng, 'randint', return_value=12), \
             patch.object(rng, 'choice', return_value=hyfuzz.NEST_SHAPES[3]):
            source = hyfuzz.gen_nest(rng)
        self.assertEqual(source.count('if x {'), 12)
        self.assertEqual(source.count('else {'), 12)
        self.assertEqual(source.count('fmt.println("deep")'), 1)
        self.assertLess(len(source), 4096)
class FuzzInputValidationTests(unittest.TestCase):
    def test_missing_hyb_binary_fails_closed(self):
        with tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "case.hy").write_text("fn main() {}", encoding="utf-8")
            with patch.object(sys, "argv", [
                "hyfuzz.py", "--hyb", "/nonexistent/path/to/hyb", "--corpus", corpus, "--cases", "1",
            ]), self.assertRaises(SystemExit) as failure:
                hyfuzz.main()
            self.assertTrue(bool(failure.exception.code))

    def test_directory_hyb_fails_closed(self):
        with tempfile.TemporaryDirectory() as d, tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "case.hy").write_text("fn main() {}", encoding="utf-8")
            with patch.object(sys, "argv", [
                "hyfuzz.py", "--hyb", d, "--corpus", corpus, "--cases", "1",
            ]), self.assertRaises(SystemExit) as failure:
                hyfuzz.main()
            self.assertTrue(bool(failure.exception.code))

    def test_missing_corpus_directory_fails_closed(self):
        with patch.object(sys, "argv", [
            "hyfuzz.py", "--hyb", sys.executable, "--corpus", "/nonexistent/corpus", "--cases", "1",
        ]), self.assertRaises(SystemExit) as failure:
            hyfuzz.main()
        self.assertTrue(bool(failure.exception.code))

    def test_file_corpus_fails_closed(self):
        with tempfile.NamedTemporaryFile() as tf:
            with patch.object(sys, "argv", [
                "hyfuzz.py", "--hyb", sys.executable, "--corpus", tf.name, "--cases", "1",
            ]), self.assertRaises(SystemExit) as failure:
                hyfuzz.main()
            self.assertTrue(bool(failure.exception.code))

    def test_non_positive_cases_fails_closed(self):
        with tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "case.hy").write_text("fn main() {}", encoding="utf-8")
            for cases in ("0", "-5"):
                with self.subTest(cases=cases):
                    with patch.object(sys, "argv", [
                        "hyfuzz.py", "--hyb", sys.executable, "--corpus", corpus, "--cases", cases,
                    ]), self.assertRaises(SystemExit) as failure:
                        hyfuzz.main()
                    self.assertTrue(bool(failure.exception.code))

    def test_non_positive_timeout_fails_closed(self):
        with tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "case.hy").write_text("fn main() {}", encoding="utf-8")
            for timeout in ("0", "-1.0", "nan", "inf", "-inf"):
                with self.subTest(timeout=timeout):
                    with patch.object(sys, "argv", [
                        "hyfuzz.py", "--hyb", sys.executable, "--corpus", corpus, "--cases", "1", "--timeout", timeout,
                    ]), self.assertRaises(SystemExit) as failure:
                        hyfuzz.main()
                    self.assertTrue(bool(failure.exception.code))

    def test_finite_positive_timeout_accepted(self):
        with tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "case.hy").write_text("fn main() {}", encoding="utf-8")
            with patch.object(sys, "argv", [
                "hyfuzz.py", "--hyb", sys.executable, "--corpus", corpus, "--cases", "1", "--timeout", "2.5",
            ]), patch.object(hyfuzz, "check_one", return_value=(None, True)):
                # Returns cleanly without exiting with error
                hyfuzz.main()

    def test_whitespace_only_or_subdirectory_corpus_entries_do_not_pass_as_valid_corpus(self):
        with tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "subdir.hy").mkdir()
            Path(corpus, "empty.hy").write_text("   \n\t\n", encoding="utf-8")
            with patch.object(sys, "argv", [
                "hyfuzz.py", "--hyb", sys.executable, "--corpus", corpus, "--cases", "1",
            ]), self.assertRaises(SystemExit) as failure:
                hyfuzz.main()
            self.assertIn("no corpus programs found", str(failure.exception))

    def test_invalid_utf8_corpus_file_fails_closed(self):
        with tempfile.TemporaryDirectory() as corpus:
            Path(corpus, "corrupt.hy").write_bytes(b"\xff\xfe\x00")
            with patch.object(sys, "argv", [
                "hyfuzz.py", "--hyb", sys.executable, "--corpus", corpus, "--cases", "1",
            ]), self.assertRaises(SystemExit) as failure:
                hyfuzz.main()
            self.assertIn("cannot read corpus file", str(failure.exception))

    def test_invalid_failures_dir_fails_closed_even_when_all_cases_pass(self):
        with tempfile.TemporaryDirectory() as corpus, tempfile.NamedTemporaryFile() as existing_file:
            Path(corpus, "case.hy").write_text("fn main() {}", encoding="utf-8")
            for bad_dir in ("   ", existing_file.name):
                with self.subTest(bad_dir=bad_dir), patch.object(sys, "argv", [
                    "hyfuzz.py", "--hyb", sys.executable, "--corpus", corpus,
                    "--cases", "1", "--failures-dir", bad_dir,
                ]), patch.object(hyfuzz, "check_one", return_value=(None, True)), \
                        contextlib.redirect_stderr(io.StringIO()) as err:
                    with self.assertRaises(SystemExit) as failure:
                        hyfuzz.main()
                    self.assertEqual(failure.exception.code, 2)
                    self.assertIn("cannot save failure artifact", err.getvalue())

    def test_check_one_requests_utf8_replacement_decoding(self):
        with tempfile.TemporaryDirectory() as workdir:
            captured = {}

            def fake_run(cmd, **kwargs):
                captured.update(kwargs)
                return subprocess.CompletedProcess(cmd, 1, "diagnostic \ufffd", "")

            with patch.object(hyfuzz.subprocess, "run", side_effect=fake_run):
                bad, accepted = hyfuzz.check_one("hyb", "fn main() {}", workdir, 1)
            self.assertIsNone(bad)
            self.assertFalse(accepted)
            self.assertEqual(captured.get("encoding"), "utf-8")
            self.assertEqual(captured.get("errors"), "replace")



class CorpusBoundaryAndReportingTests(unittest.TestCase):
    def test_load_corpus_rejects_escaping_symlink(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            outside = root / "outside.hy"
            outside.write_text("fn main() {}\n", encoding="utf-8")
            corpus = root / "corpus"
            corpus.mkdir()
            (corpus / "01-escape.hy").symlink_to(outside)
            with self.assertRaises(SystemExit) as cm:
                hyfuzz.load_corpus(str(corpus))
            self.assertIn("escapes corpus directory", str(cm.exception))

    def test_load_corpus_handles_unreadable_dir_without_traceback(self):
        with tempfile.TemporaryDirectory() as tmp:
            missing = Path(tmp) / "missing"
            with self.assertRaises(SystemExit) as cm:
                hyfuzz.load_corpus(str(missing))
            self.assertIn("cannot list corpus directory", str(cm.exception))

    def test_early_stop_reports_actual_executed_cases_count(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            corpus = root / "corpus"
            corpus.mkdir()
            (corpus / "01-ok.hy").write_text("fn main() {}\n", encoding="utf-8")
            crashing_hyb = root / "hyb"
            crashing_hyb.write_text("#!/bin/sh\necho panicked at boom >&2\nexit 1\n", encoding="utf-8")
            crashing_hyb.chmod(0o700)
            res = subprocess.run(
                [sys.executable, str(Path(hyfuzz.__file__)),
                 "--hyb", str(crashing_hyb), "--corpus", str(corpus),
                 "--cases", "50", "--seed", "1"],
                capture_output=True, text=True, timeout=15,
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("hyfuzz: 10 cases,", res.stdout)
            self.assertNotIn("hyfuzz: 50 cases,", res.stdout)

if __name__ == "__main__":
    unittest.main()
