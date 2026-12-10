#!/usr/bin/env python3
"""Offline unit tests for tools/env.sh --check exact pin matching."""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ENV_SH = ROOT / "tools" / "env.sh"


class EnvShCheckTests(unittest.TestCase):
    def _run_check(self, go_out: str, rustc_out: str, extra_args=("--check",)):
        with tempfile.TemporaryDirectory(prefix="hybrid-env-test-") as td:
            bin_dir = Path(td)
            # Symlink standard tools (deliberately omitting `rg`)
            for util in ("bash", "awk", "df", "tail", "free", "head", "nproc"):
                found = shutil.which(util)
                if found:
                    (bin_dir / util).symlink_to(found)
            for name, out in (("go", go_out), ("rustc", rustc_out)):
                shim = bin_dir / name
                shim.write_text(f"#!{sys.executable}\nprint({out!r})\n", encoding="utf-8")
                shim.chmod(0o755)
            # Ensure PATH puts our shims before /home/z/tools/... by checking via a tiny wrapper
            # that overrides PATH after sourcing env.sh, or running bash with env.sh directly.
            # env.sh prepends /home/z/tools/go/bin:/home/z/.cargo/bin (absent in test env).
            return subprocess.run(
                ["bash", str(ENV_SH), *extra_args],
                env={"PATH": str(bin_dir)},
                capture_output=True, text=True, encoding="utf-8", timeout=15,
            )

    def test_exact_pins_pass_without_rg(self):
        res = self._run_check("go version go1.26.9 linux/amd64", "rustc 1.99.0 (abc 2026-09-28)")
        self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
        self.assertNotIn("WARN:", res.stdout)

    def test_longer_go_version_suffix_does_not_match_pin(self):
        res = self._run_check("go version go1.26.90 linux/amd64", "rustc 1.99.0 (abc 2026-09-28)")
        self.assertEqual(res.returncode, 1, res.stdout + res.stderr)
        self.assertIn("WARN: go (go1.26.90) != go1.26.9", res.stdout)

    def test_regex_wildcard_in_go_version_does_not_match_pin(self):
        res = self._run_check("go version go1X26Y9 linux/amd64", "rustc 1.99.0 (abc 2026-09-28)")
        self.assertEqual(res.returncode, 1, res.stdout + res.stderr)
        self.assertIn("WARN: go (go1X26Y9) != go1.26.9", res.stdout)

    def test_mismatched_rustc_pin_fails_check(self):
        res = self._run_check("go version go1.26.9 linux/amd64", "rustc 1.99.01 (abc 2026-09-28)")
        self.assertEqual(res.returncode, 1, res.stdout + res.stderr)
        self.assertIn("WARN: rustc (1.99.01) != 1.99.0", res.stdout)

    def test_unknown_flag_exits_2(self):
        res = self._run_check("go version go1.26.9 linux/amd64", "rustc 1.99.0 (abc)", extra_args=("--bogus",))
        self.assertEqual(res.returncode, 2)
        self.assertIn("usage:", res.stderr)


if __name__ == "__main__":
    unittest.main()
