#!/usr/bin/env python3
"""Unit tests for spikes/spike1-call-overhead/work/run.sh."""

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


def _setup_sandbox(root: Path, go_behavior: str = "pass", cargo_behavior: str = "pass") -> tuple[Path, Path]:
    work = root / "work"
    (work / "rustrt").mkdir(parents=True)
    (work / "rustbench").mkdir(parents=True)
    (work / "go").mkdir(parents=True)
    shutil.copy2(RUN_SH, work / "run.sh")

    fake_bin = root / "bin"
    fake_bin.mkdir()
    _make_exec(
        fake_bin / "cargo",
        f"""#!/usr/bin/env bash
set -e
if [ "$1" = "build" ]; then
  tdir="${{CARGO_TARGET_DIR:-$PWD/target}}"
  mkdir -p "$tdir/release"
  printf 'fake-lib' > "$tdir/release/librustrt.a"
  exit 0
fi
if [ "$1" = "run" ]; then
  if [ "{cargo_behavior}" = "fail" ]; then
    echo "rustbench failed" >&2
    exit 1
  fi
  echo "rustbench ok"
  exit 0
fi
exit 0
""",
    )
    _make_exec(
        fake_bin / "go",
        f"""#!/usr/bin/env bash
if [ "{go_behavior}" = "fail-probe" ] && [[ "$*" == *"TestAsm"* ]]; then
  echo "--- FAIL: TestAsm"
  exit 1
fi
if [ "{go_behavior}" = "fail-bench" ] && [[ "$*" == *"-bench"* ]]; then
  echo "FAIL bench"
  exit 1
fi
echo "PASS"
exit 0
""",
    )
    return work, fake_bin


class Spike1RunShTests(unittest.TestCase):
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
            self.assertFalse(
                (work / "rustrt" / "target" / "release" / "release").exists()
                or (work / "rustrt" / "target" / "release" / "release").is_symlink(),
                "self-referential symlink rustrt/target/release/release was created",
            )

    def test_relative_cargo_target_dir_resolves_from_caller_cwd(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work, fake_bin = _setup_sandbox(root)
            env = dict(os.environ)
            env["PATH"] = f"{fake_bin}:/usr/bin:/bin"
            env["CARGO_TARGET_DIR"] = "custom-target"
            proc = subprocess.run(
                ["bash", str(work / "run.sh")],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            link = work / "rustrt" / "target" / "release"
            self.assertTrue(link.is_symlink())
            self.assertTrue((link / "librustrt.a").is_file())

    def test_probe_go_test_failure_is_not_masked_by_tee(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work, fake_bin = _setup_sandbox(root, go_behavior="fail-probe")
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

    def test_bench_go_test_failure_is_not_masked_by_tee(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work, fake_bin = _setup_sandbox(root, go_behavior="fail-bench")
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

    def test_rustbench_failure_is_not_masked_by_tee(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work, fake_bin = _setup_sandbox(root, cargo_behavior="fail")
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
