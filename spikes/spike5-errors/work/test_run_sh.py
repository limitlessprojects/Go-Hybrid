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


def _setup_sandbox(tmp: Path, *, probe_build_fail: bool = False, analyze_exit: int = 0) -> tuple[Path, Path]:
    work = tmp / "work"
    (work / "rust").mkdir(parents=True)
    (work / "go").mkdir(parents=True)
    shutil.copy2(RUN_SH, work / "run.sh")
    _make_exe(
        work / "analyze.py",
        f"#!/usr/bin/env python3\nimport sys\nsys.exit({analyze_exit})\n",
    )
    bin_dir = tmp / "bin"
    bin_dir.mkdir()
    _make_exe(
        bin_dir / "cargo",
        """#!/usr/bin/env bash
set -e
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  case "$CARGO_TARGET_DIR" in
    /*) out="$CARGO_TARGET_DIR/release" ;;
    *)  out="$(pwd)/$CARGO_TARGET_DIR/release" ;;
  esac
else
  out="$(pwd)/target/release"
fi
mkdir -p "$out"
touch "$out/libhyerr.a"
""",
    )
    _make_exe(bin_dir / "gofmt", "#!/usr/bin/env bash\nexit 0\n")
    probe_snippet = (
        'echo "FAIL\tspike5 [build failed]"; exit 1'
        if probe_build_fail
        else 'echo "ok\tspike5\t0.001s"; exit 0'
    )
    _make_exe(
        bin_dir / "go",
        f"""#!/usr/bin/env bash
if [ "$1" = "vet" ]; then
  exit 0
fi
if [ "$1" = "test" ] && [ "$2" = "./spike5/" ] && [ "$3" = "-race" ]; then
  {probe_snippet}
fi
echo "BenchmarkErr-2 1 10 ns/op 0 B/op 0 allocs/op"
exit 0
""",
    )
    return work, bin_dir


class TestSpike5RunSh(unittest.TestCase):
    def _run(self, work: Path, bin_dir: Path, extra_env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
        env = os.environ.copy()
        env.pop("CARGO_TARGET_DIR", None)
        env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
        if extra_env:
            env.update(extra_env)
        return subprocess.run(
            ["bash", str(work / "run.sh")],
            cwd=work,
            env=env,
            capture_output=True,
            text=True,
            timeout=20,
        )

    def test_fails_when_probe_build_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            work, bin_dir = _setup_sandbox(Path(td), probe_build_fail=True)
            res = self._run(work, bin_dir)
            self.assertNotEqual(res.returncode, 0, f"expected non-zero on probe build failure; stdout={res.stdout}")

    def test_fails_when_analyze_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            work, bin_dir = _setup_sandbox(Path(td), analyze_exit=1)
            res = self._run(work, bin_dir)
            self.assertNotEqual(res.returncode, 0, f"expected non-zero on analyze.py failure; stdout={res.stdout}")

    def test_unset_cargo_target_dir_no_self_symlink(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            work, bin_dir = _setup_sandbox(Path(td))
            res = self._run(work, bin_dir)
            self.assertEqual(res.returncode, 0, f"stderr={res.stderr}\nstdout={res.stdout}")
            self.assertFalse((work / "rust" / "target" / "release" / "release").is_symlink())

    def test_relative_cargo_target_dir_resolves_symlink(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            work, bin_dir = _setup_sandbox(Path(td))
            res = self._run(work, bin_dir, extra_env={"CARGO_TARGET_DIR": "custom-target"})
            self.assertEqual(res.returncode, 0, f"stderr={res.stderr}\nstdout={res.stdout}")
            self.assertTrue((work / "rust" / "target" / "release" / "libhyerr.a").exists())


if __name__ == "__main__":
    unittest.main()
