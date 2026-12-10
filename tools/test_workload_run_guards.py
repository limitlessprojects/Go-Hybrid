"""Offline regression tests for benchmarks/workloads/run.sh CSV resolution and strict mode."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class WorkloadRunCsvAndStrictTests(unittest.TestCase):
    def test_relative_csv_path_resolves_against_caller_cwd_and_populates_rows(self):
        with tempfile.TemporaryDirectory(prefix="hybrid-wl-csv-") as td:
            root = Path(td)
            workloads = root / "benchmarks/workloads"
            for d in ("go", "rust", "hy"):
                (workloads / d).mkdir(parents=True)
            (root / "runtime/go").mkdir(parents=True)
            (root / "runtime/go/r.go").write_text("package main\n", encoding="utf-8")
            (workloads / "go/main.go").write_text("package main\n", encoding="utf-8")
            runner = workloads / "run.sh"
            runner.write_text((ROOT / "benchmarks/workloads/run.sh").read_text(encoding="utf-8"), encoding="utf-8")
            runner.chmod(0o755)

            bindir = root / "bin"
            bindir.mkdir()
            stub = f"""#!{sys.executable}
from pathlib import Path
import sys
tool = Path(sys.argv[0]).name
args = sys.argv[1:]
if tool == "go":
    out = Path(args[args.index("-o") + 1])
    lines = ["alloc p50=10ns p99=20ns mean=12.5ns n=100", "load p50=30ns p99=40ns mean=35.0ns n=100"]
elif tool == "cargo":
    out = Path("target/release/workloads")
    lines = ["alloc p50=11ns p99=21ns mean=13.5ns n=100", "load p50=31ns p99=41ns mean=36.0ns n=100"]
elif tool == "hyb" and args[0] == "build":
    out = Path(args[args.index("-o") + 1])
    wl = "load" if "load" in args[1] else "alloc"
    lines = [f"{{wl}} p50=15ns p99=25ns mean=18.0ns n=100"]
else:
    sys.exit(0)
out.parent.mkdir(parents=True, exist_ok=True)
body = "#!/bin/sh\\n" + "".join("printf '%s\\n' '" + ln + "'\\n" for ln in lines)
out.write_text(body, encoding="utf-8")
out.chmod(0o755)
"""
            for name in ("go", "cargo", "hyb"):
                p = bindir / name
                p.write_text(stub, encoding="utf-8")
                p.chmod(0o755)

            caller = root / "caller_cwd"
            caller.mkdir()
            res = subprocess.run(
                ["bash", str(runner), "results.csv"],
                cwd=str(caller),
                env={**os.environ, "HOME": str(root), "HYB": str(bindir / "hyb"),
                     "PATH": str(bindir) + os.pathsep + os.environ.get("PATH", "")},
                capture_output=True, text=True, timeout=20,
            )
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
            csv_file = caller / "results.csv"
            self.assertTrue(csv_file.is_file(), "relative CSV must be written in caller cwd")
            self.assertFalse((workloads / "results.csv").exists())
            rows = csv_file.read_text(encoding="utf-8").splitlines()
            self.assertEqual(rows[0], "lang,workload,p50_ns,p99_ns,mean_ns,n")
            self.assertEqual(len(rows), 7)
            self.assertIn("go,alloc,10,20,12.5,100", rows)
            self.assertIn("rust,load,31,41,36.0,100", rows)
            self.assertIn("hybrid,alloc,15,25,18.0,100", rows)


if __name__ == "__main__":
    unittest.main()
