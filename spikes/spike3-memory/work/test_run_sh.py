#!/usr/bin/env python3
"""Unit tests for spikes/spike3-memory/work/run.sh."""

from __future__ import annotations

import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

WORK_DIR = Path(__file__).resolve().parent
RUN_SH = WORK_DIR / "run.sh"


def _make_exec(path: Path, body: str) -> None:
    path.write_text(body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def _setup_sandbox(
    root: Path,
    probe_mode: str = "pass",
    analyze_mode: str = "pass",
) -> tuple[Path, Path]:
    work = root / "work"
    (work / "rust").mkdir(parents=True)
    (work / "go").mkdir(parents=True)
    shutil.copy2(RUN_SH, work / "run.sh")
    _make_exec(
        work / "analyze.py",
        f"""#!/usr/bin/env python3
import sys
if "{analyze_mode}" == "fail":
    sys.stderr.write("analyze boom\\n")
    sys.exit(1)
print("analyze ok")
""",
    )

    fake_bin = root / "bin"
    fake_bin.mkdir()
    _make_exec(
        fake_bin / "cargo",
        """#!/usr/bin/env bash
set -e
tdir="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p "$tdir/release"
printf 'fake-lib' > "$tdir/release/libhyarena.a"
""",
    )
    _make_exec(fake_bin / "gofmt", "#!/usr/bin/env bash\nexit 0\n")
    _make_exec(
        fake_bin / "go",
        f"""#!/usr/bin/env bash
if [ "$1" = "vet" ]; then
  exit 0
fi
if [[ "$*" == *"-race"* ]]; then
  if [ "{probe_mode}" = "build-fail" ]; then
    echo "FAIL\tspike3 [build failed]"
    exit 2
  fi
  echo "--- PASS: TestSafe"
  echo "ok\tspike3"
  exit 0
fi
if [[ "$*" == *"-bench"* ]]; then
  echo "BenchmarkSample-4\t100\t10.0 ns/op\t0 B/op\t0 allocs/op"
  exit 0
fi
echo "PASS"
exit 0
""",
    )
    return work, fake_bin


class Spike3RunShTests(unittest.TestCase):
    def test_unset_cargo_target_dir_does_not_create_self_symlink(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work, fake_bin = _setup_sandbox(root)
            env = {k: v for k, v in os.environ.items() if k != "CARGO_TARGET_DIR"}
            env["PATH"] = f"{fake_bin}:/usr/bin:/bin"
            proc = subprocess.run(
                ["bash", str(work / "run.sh")],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            nested = work / "rust" / "target" / "release" / "release"
            self.assertFalse(nested.exists() or nested.is_symlink())

    def test_relative_cargo_target_dir_resolves_from_caller_cwd(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work, fake_bin = _setup_sandbox(root)
            env = dict(os.environ)
            env["PATH"] = f"{fake_bin}:/usr/bin:/bin"
            env["CARGO_TARGET_DIR"] = "custom-rust-target"
            proc = subprocess.run(
                ["bash", str(work / "run.sh")],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            link = work / "rust" / "target" / "release"
            self.assertTrue(link.is_symlink())
            self.assertTrue((link / "libhyarena.a").is_file())

    def test_probe_build_failure_does_not_false_pass(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work, fake_bin = _setup_sandbox(root, probe_mode="build-fail")
            env = {k: v for k, v in os.environ.items() if k != "CARGO_TARGET_DIR"}
            env["PATH"] = f"{fake_bin}:/usr/bin:/bin"
            proc = subprocess.run(
                ["bash", str(work / "run.sh")],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(proc.returncode, 0)

    def test_analyze_failure_is_not_masked(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work, fake_bin = _setup_sandbox(root, analyze_mode="fail")
            env = {k: v for k, v in os.environ.items() if k != "CARGO_TARGET_DIR"}
            env["PATH"] = f"{fake_bin}:/usr/bin:/bin"
            proc = subprocess.run(
                ["bash", str(work / "run.sh")],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(proc.returncode, 0)


if __name__ == "__main__":
    unittest.main()
