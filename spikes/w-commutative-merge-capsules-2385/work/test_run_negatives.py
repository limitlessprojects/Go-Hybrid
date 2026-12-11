#!/usr/bin/env python3
"""Offline unit tests for spikes/w-commutative-merge-capsules-2385/work/run_negatives.sh."""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

WORK = Path(__file__).resolve().parent
SCRIPT = WORK / "run_negatives.sh"


class RunNegativesTests(unittest.TestCase):
    def _setup_copy(self, td: Path, fake_go_body: str | None = None) -> tuple[Path, dict]:
        wdir = td / "work"
        neg = wdir / "negative"
        neg.mkdir(parents=True)
        shutil.copy2(SCRIPT, wdir / "run_negatives.sh")
        for f in ("uam_after_shard_finish.go", "uam_after_capsule_settle.go"):
            shutil.copy2(WORK / "negative" / f, neg / f)

        bin_dir = td / "bin"
        bin_dir.mkdir()
        # Symlink core utilities needed by the script, omitting real `go`
        for util in ("bash", "dirname", "grep"):
            found = shutil.which(util)
            if found:
                (bin_dir / util).symlink_to(found)
        if fake_go_body is not None:
            go_shim = bin_dir / "go"
            go_shim.write_text(f"#!{sys.executable}\n{fake_go_body}", encoding="utf-8")
            go_shim.chmod(0o755)
        env = {"PATH": str(bin_dir)}
        return wdir / "run_negatives.sh", env

    def test_passes_when_go_rejects_with_type_error(self):
        with tempfile.TemporaryDirectory() as td:
            script, env = self._setup_copy(
                Path(td),
                "import sys\n"
                "sys.stderr.write('cannot use moved (variable of type Settled) as Active in argument to merge.Mutate\\n')\n"
                "sys.exit(1)\n",
            )
            res = subprocess.run(["bash", str(script)], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
        self.assertIn("PASS: both negative witness tests rejected", res.stdout)

    def test_fails_when_go_toolchain_missing(self):
        with tempfile.TemporaryDirectory() as td:
            script, env = self._setup_copy(Path(td), fake_go_body=None)
            res = subprocess.run(["bash", str(script)], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(res.returncode, 1)
        self.assertIn("go toolchain not found", res.stderr)

    def test_fails_when_negative_witness_compiles(self):
        with tempfile.TemporaryDirectory() as td:
            script, env = self._setup_copy(Path(td), "import sys\nsys.exit(0)\n")
            res = subprocess.run(["bash", str(script)], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(res.returncode, 1)
        self.assertIn("compiled", res.stderr)

    def test_fails_on_unrelated_build_error_instead_of_false_pass(self):
        with tempfile.TemporaryDirectory() as td:
            script, env = self._setup_copy(
                Path(td),
                "import sys\nsys.stderr.write('go: go.mod file not found in current directory\\n')\nsys.exit(1)\n",
            )
            res = subprocess.run(["bash", str(script)], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(res.returncode, 1)
        self.assertIn("unexpected reason", res.stderr)

    def test_fails_when_fixture_file_is_missing(self):
        with tempfile.TemporaryDirectory() as td:
            script, env = self._setup_copy(
                Path(td),
                "import sys\nsys.stderr.write('cannot use x as y\\n')\nsys.exit(1)\n",
            )
            (script.parent / "negative" / "uam_after_capsule_settle.go").unlink()
            res = subprocess.run(["bash", str(script)], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(res.returncode, 1)
        self.assertIn("missing negative witness file", res.stderr)


if __name__ == "__main__":
    unittest.main()
