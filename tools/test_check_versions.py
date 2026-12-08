"""Regression tests for tools/check-versions.sh (the version-drift guard).

Each case copies the files the script reads into a temporary tree, applies
one edit, and runs the real script with --no-toolchain. The toolchain cases
also plant a sandbox env.sh (custom RUSTUP_HOME/CARGO_HOME/PATH) to prove the
pins are read in an isolated shell and the probes keep the caller's PATH
(issue #5295).
"""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
FILES = (
    "tools/check-versions.sh",
    "tools/env.sh",
    "README.md",
    "PLAN.md",
    "compiler/crates/hyb/src/main.rs",
    "compiler/crates/hyb/build.rs",
)


class CheckVersionsTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="hybrid-check-versions-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        for name in FILES:
            target = self.root / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / name, target)

    def edit(self, name, old, new):
        path = self.root / name
        text = path.read_text(encoding="utf-8")
        self.assertIn(old, text, f"fixture text missing from {name}")
        path.write_text(text.replace(old, new), encoding="utf-8")

    def run_check(self):
        return subprocess.run(
            ["bash", str(self.root / "tools/check-versions.sh"), "--no-toolchain"],
            cwd=self.root, capture_output=True, text=True, timeout=30, check=False,
        )

    def assertConsistent(self):
        result = self.run_check()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("versions: CONSISTENT", result.stdout)

    def assertDrift(self, needle):
        result = self.run_check()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("FAIL: " + needle, result.stdout)

    def test_current_tree_is_consistent(self):
        self.assertConsistent()

    def test_sentence_ending_period_still_matches(self):
        self.edit("README.md", "(Go 1.26.9 / Rust 1.99.0):", "(Go 1.26.9. Rust 1.99.0.)")
        self.assertConsistent()

    def test_readme_longer_go_version_is_drift(self):
        self.edit("README.md", "Go 1.26.9", "Go 1.26.91")
        self.assertDrift("README.md does not name Go 1.26.9")

    def test_readme_longer_rust_version_is_drift(self):
        self.edit("README.md", "Rust 1.99.0", "Rust 1.99.01")
        self.assertDrift("README.md does not name Rust 1.99.0")

    def test_readme_dots_are_literal(self):
        self.edit("README.md", "Go 1.26.9", "Go 1x26x9")
        self.assertDrift("README.md does not name Go 1.26.9")

    def test_bumped_pin_with_stale_longer_readme_is_drift(self):
        # Pin moves to go1.26.1 while README still says 1.26.12: a substring
        # match used to read this as consistent.
        self.edit("tools/env.sh", 'PINNED_GO="go1.26.9"', 'PINNED_GO="go1.26.1"')
        self.edit("README.md", "Go 1.26.9", "Go 1.26.12")
        self.edit("PLAN.md", "- Go: **go1.26.9**", "- Go: **go1.26.1**")
        self.edit("compiler/crates/hyb/src/main.rs", '"go1.26.9"', '"go1.26.1"')
        self.assertDrift("README.md does not name Go 1.26.1")

    def test_plan_history_mention_does_not_satisfy_environment_row(self):
        self.edit("PLAN.md", "- Go: **go1.26.9**", "- Go: **go1.26.8**")
        self.assertDrift("PLAN.md does not name go1.26.9")

    def test_plan_rust_environment_row_is_checked(self):
        self.edit("PLAN.md", "- Rust: **1.99.0**", "- Rust: **1.98.0**")
        self.assertDrift("PLAN.md does not name rust 1.99.0")

    def test_hyb_default_pin_dots_are_literal(self):
        self.edit("compiler/crates/hyb/src/main.rs", '"go1.26.9"', '"go1x26x9"')
        self.assertDrift("hyb default pin (compiler/crates/hyb/src/main.rs) != go1.26.9")

    def test_build_guard_default_pin_dots_are_literal(self):
        self.edit("compiler/crates/hyb/build.rs", '"1.99.0"', '"1x99x0"')
        self.assertDrift("hyb build.rs DEFAULT_PIN != rust 1.99.0")

    def test_build_guard_stale_default_pin_is_drift(self):
        self.edit("compiler/crates/hyb/build.rs", '"1.99.0"', '"1.98.0"')
        self.assertDrift("hyb build.rs DEFAULT_PIN != rust 1.99.0")


    def toolchain_check(self, *, go_exit=0, rust_exit=0, silent=False, skip=False):
        # Use real subprocesses but only our two local shell fixtures: neither
        # the installed toolchains nor the host's private environment is read.
        bindir = self.root / "fixture-bin"
        bindir.mkdir(exist_ok=True)
        # A caller-side sandbox fixture: tools/env.sh exports these into the
        # sourcing shell, so they must not leak over the caller's own PATH.
        sandbox_bindir = self.root / "sandbox-bin"
        sandbox_bindir.mkdir(exist_ok=True)
        for name, output in (
            ("go", "go version go1.26.9 sandbox/fixture"),
            ("rustc", "rustc 1.98.0 (sandbox/fixture)"),
        ):
            executable = sandbox_bindir / name
            lines = "#!/bin/sh\n" + "exit " + str(go_exit if name == "go" else rust_exit) + "\n"
            if not silent:
                lines = "#!/bin/sh\n" + "printf '%s\\n' '" + output + "'\n" + lines
            executable.write_text(lines, encoding="utf-8")
            executable.chmod(0o755)
        (self.root / "tools/env.sh").write_text(
            (ROOT / "tools/env.sh").read_text(encoding="utf-8")
            + '\nexport RUSTUP_HOME="' + str(self.root / "sandbox-rustup") + '"\n'
            + '\nexport CARGO_HOME="' + str(self.root / "sandbox-cargo") + '"\n'
            + '\nexport PATH="' + str(bindir) + ':' + str(sandbox_bindir) + ':/usr/bin:/bin"\n',
            encoding="utf-8",
        )
        for name, output, status in (
            ("go", "go version go1.26.9 test/fixture", go_exit),
            ("rustc", "rustc 1.99.0 (fixture)", rust_exit),
        ):
            executable = bindir / name
            executable.write_text(
                "#!/bin/sh\n"
                + ("" if silent else "printf '%s\\n' '" + output + "'\n")
                + "exit " + str(status) + "\n", encoding="utf-8"
            )
            executable.chmod(0o755)
        command = ["/bin/bash", str(self.root / "tools/check-versions.sh")]
        if skip:
            command.append("--no-toolchain")
        return subprocess.run(command, cwd=self.root, capture_output=True,
                              text=True, timeout=30, check=False,
                              env={"PATH": str(self.root / "fixture-bin") + ":/usr/bin:/bin",
                                   "HOME": str(self.root),
                                   "TMPDIR": str(self.root), "LC_ALL": "C"})

    def test_matching_toolchain_probes_succeed(self):
        result = self.toolchain_check()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("installed go == go1.26.9", result.stdout)
        self.assertIn("installed rustc == 1.99.0", result.stdout)

    def test_nonzero_probes_cannot_pass_on_matching_stdout(self):
        for tool in ("go", "rustc"):
            with self.subTest(tool=tool):
                result = self.toolchain_check(go_exit=7 if tool == "go" else 0,
                                              rust_exit=7 if tool == "rustc" else 0)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn("FAIL: " + tool + " version probe failed (exit 7)", result.stdout)
                self.assertNotIn("versions: CONSISTENT", result.stdout)

    def test_silent_unconfigured_shims_keep_existing_skip_contract(self):
        result = self.toolchain_check(go_exit=1, rust_exit=1, silent=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("go shim unusable", result.stdout)
        self.assertIn("rustc shim has no default toolchain", result.stdout)

    def test_no_toolchain_keeps_probes_optional(self):
        result = self.toolchain_check(go_exit=7, rust_exit=7, skip=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("installed go", result.stdout)
        self.assertNotIn("installed rustc", result.stdout)


if __name__ == "__main__":
    unittest.main()
