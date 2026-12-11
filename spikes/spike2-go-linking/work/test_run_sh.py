import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

RUN_SH = Path(__file__).resolve().parent / "run.sh"


def _make_exe(path: Path, body: str) -> None:
    path.write_text(body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


class TestSpike2RunSh(unittest.TestCase):
    def test_missing_go_fails_cleanly(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            work = Path(td) / "work"
            work.mkdir()
            shutil.copy2(RUN_SH, work / "run.sh")
            res = subprocess.run(
                ["bash", str(work / "run.sh")],
                cwd=work,
                env={"PATH": "/usr/bin:/bin"},
                capture_output=True,
                text=True,
                timeout=15,
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("go binary not found", res.stderr + res.stdout)

    def test_missing_librustrt_does_not_abort_unbound_r4(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work = root / "spikes" / "spike2-go-linking" / "work"
            work.mkdir(parents=True)
            shutil.copy2(RUN_SH, work / "run.sh")
            (work / "sample.hy").write_text("fn main() {}\n", encoding="utf-8")
            (work / "emit.py").write_text(
                "import sys, pathlib\npathlib.Path(sys.argv[2]).write_text('package hygen\\n', encoding='utf-8')\n",
                encoding="utf-8",
            )
            bin_dir = root / "bin"
            bin_dir.mkdir()
            _make_exe(bin_dir / "gofmt", "#!/usr/bin/env bash\nexit 0\n")
            _make_exe(bin_dir / "go", "#!/usr/bin/env bash\nexit 1\n")
            env = os.environ.copy()
            env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
            res = subprocess.run(
                ["bash", str(work / "run.sh")],
                cwd=work,
                env=env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertNotIn("unbound variable", res.stderr)
            self.assertIn("SUMMARY:", res.stdout)

    def test_emit_failure_recorded_not_silently_ignored(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            work = root / "spikes" / "spike2-go-linking" / "work"
            work.mkdir(parents=True)
            shutil.copy2(RUN_SH, work / "run.sh")
            (work / "sample.hy").write_text("fn main() {}\n", encoding="utf-8")
            (work / "emit.py").write_text("import sys; sys.exit(1)\n", encoding="utf-8")
            bin_dir = root / "bin"
            bin_dir.mkdir()
            _make_exe(bin_dir / "gofmt", "#!/usr/bin/env bash\nexit 0\n")
            _make_exe(bin_dir / "go", "#!/usr/bin/env bash\nexit 0\n")
            env = os.environ.copy()
            env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
            res = subprocess.run(
                ["bash", str(work / "run.sh")],
                cwd=work,
                env=env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("emit.py failed", res.stdout + res.stderr)


if __name__ == "__main__":
    unittest.main()
