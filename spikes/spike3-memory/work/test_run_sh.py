#!/usr/bin/env python3
"""Unit tests for spikes/spike3-memory/work/run.sh."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

RUN_SH = Path(__file__).resolve().parent / "run.sh"


class Spike3RunShTests(unittest.TestCase):
    def _make_sandbox(self, td, probe_fail_build=False, analyze_fail=False):
        root = Path(td)
        work = root / "work"
        (work / "rust").mkdir(parents=True)
        (work / "go").mkdir(parents=True)
        shutil.copy2(RUN_SH, work / "run.sh")
        (work / "analyze.py").write_text(
            f"import sys\nsys.exit({1 if analyze_fail else 0})\n", encoding="utf-8"
        )
        shims = root / "shims"
        shims.mkdir()
        (shims / "cargo").write_text(
            '#!/bin/sh\ndest="${CARGO_TARGET_DIR:-target}/release"\nmkdir -p "$dest"\nprintf "lib" > "$dest/libhyarena.a"\n',
            encoding="utf-8",
        )
        (shims / "gofmt").write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        probe = 'echo "[build failed]"\nexit 1\n' if probe_fail_build else 'echo "--- PASS: TestOk"\necho "ok"\nexit 0\n'
        (shims / "go").write_text(
            '#!/bin/sh\nif [ "$1" = "vet" ]; then exit 0; fi\ncase "$*" in\n'
            f'  *-race*)\n{probe}    ;;\n'
            '  *-bench*) echo "BenchmarkStub-2 100 10 ns/op 0 B/op 0 allocs/op"; exit 0;;\n'
            '  *) exit 0;;\nesac\n',
            encoding="utf-8",
        )
        for s in shims.iterdir():
            s.chmod(0o755)
        env = dict(os.environ)
        env.pop("CARGO_TARGET_DIR", None)
        env["PATH"] = f"{shims}:{env.get('PATH', '')}"
        return root, work, env

    def test_unset_cargo_target_dir_no_self_symlink(self):
        with tempfile.TemporaryDirectory() as td:
            _, work, env = self._make_sandbox(td)
            res = subprocess.run(["bash", str(work / "run.sh")], env=env, capture_output=True, text=True)
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
            self.assertFalse((work / "rust/target/release/release").exists())

    def test_relative_cargo_target_dir_resolves_from_caller_cwd(self):
        with tempfile.TemporaryDirectory() as td:
            root, work, env = self._make_sandbox(td)
            env["CARGO_TARGET_DIR"] = "custom-target"
            res = subprocess.run(["bash", str(work / "run.sh")], cwd=str(root), env=env, capture_output=True, text=True)
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
            link = work / "rust/target/release"
            self.assertTrue(link.is_symlink())
            self.assertEqual(link.resolve(), (root / "custom-target/release").resolve())

    def test_probe_build_failure_fails_run_sh(self):
        with tempfile.TemporaryDirectory() as td:
            _, work, env = self._make_sandbox(td, probe_fail_build=True)
            res = subprocess.run(["bash", str(work / "run.sh")], env=env, capture_output=True, text=True)
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("PROBES FAILED", res.stdout)

    def test_analyze_failure_propagates(self):
        with tempfile.TemporaryDirectory() as td:
            _, work, env = self._make_sandbox(td, analyze_fail=True)
            res = subprocess.run(["bash", str(work / "run.sh")], env=env, capture_output=True, text=True)
            self.assertNotEqual(res.returncode, 0)


if __name__ == "__main__":
    unittest.main()
