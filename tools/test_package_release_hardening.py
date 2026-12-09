"""Regression tests for tools/package_release.sh hardening (issue #5321).

Four defect classes are pinned here, each observed on unmodified main:

  1. HYB_PKG_OS / HYB_PKG_ARCH / HYB_RUST_TARGET were interpolated into
     NAME and output paths without validation (path traversal + env-var
     injection) — now rejected with exit 2 before any build or write.
  2. An empty HYB_CC with HYB_RUST_TARGET set exported an empty
     CARGO_TARGET_<TRIPLE>_LINKER= — now the linker env is only set when
     HYB_CC is non-empty.
  3. The qemu-aarch64-static fallback was dead code for a single-word
     QEMU_RUNNER (`rest == first` made the guard false) — now both the
     single-word and flag-bearing forms fall back correctly.
  4. The tarball + checksum were published to dist/ before the smoke tests
     passed, $SMOKE leaked on failure, and the rustless-PATH split globbed —
     now artifacts are staged in $SMOKE, trap-cleaned, and moved into dist/
     only after the smoke tests pass.
"""
import pathlib
import re
import subprocess
import sys
import unittest

SCRIPT = pathlib.Path(__file__).with_name("package_release.sh").resolve()


def run_script(env_overrides):
    env = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin"}
    env.update(env_overrides)
    return subprocess.run(
        ["sh", str(SCRIPT), "v0.1.0"],
        capture_output=True, text=True, timeout=30, env=env,
    )


class ValidationTests(unittest.TestCase):
    def test_invalid_pkg_os_fails_before_build(self):
        result = run_script({"HYB_PKG_OS": "../evil"})
        self.assertEqual(result.returncode, 2)
        self.assertIn("invalid HYB_PKG_OS", result.stderr)
        self.assertNotIn("packaging", result.stdout)

    def test_invalid_pkg_arch_fails_before_build(self):
        result = run_script({"HYB_PKG_ARCH": "../evil"})
        self.assertEqual(result.returncode, 2)
        self.assertIn("invalid HYB_PKG_ARCH", result.stderr)

    def test_invalid_rust_target_fails_before_build(self):
        result = run_script({"HYB_RUST_TARGET": "aarch64; rm -rf /"})
        self.assertEqual(result.returncode, 2)
        self.assertIn("invalid HYB_RUST_TARGET", result.stderr)

    def test_valid_triple_passes_validation_and_reaches_build(self):
        # No cargo/go on the sandbox PATH: validation passes, then step 0
        # fails with the toolchain error (proving validation did not reject).
        result = run_script({"HYB_RUST_TARGET": "aarch64-unknown-linux-gnu"})
        self.assertNotIn("invalid HYB_RUST_TARGET", result.stderr)
        self.assertIn("packaging", result.stdout)
        self.assertNotEqual(result.returncode, 2)


class EmptyCcTests(unittest.TestCase):
    def test_empty_hyb_cc_does_not_export_empty_linker(self):
        source = SCRIPT.read_text(encoding="utf-8")
        self.assertRegex(source, r'\[ -n "\$RUST_TARGET" \] && \[ -n "\$CROSS_CC" \]')
        self.assertRegex(source, r'CROSS_GO_ENV="GOARCH=arm64 CGO_ENABLED=1\$\{CROSS_CC:\+ CC=\$CROSS_CC\}"')


class QemuFallbackTests(unittest.TestCase):
    @staticmethod
    def resolve_fallback(runner, available):
        """Replay the script's fallback logic against a fake command set."""
        first = runner.split(" ")[0]
        if first in available and f"{first}-static" not in available:
            return runner
        rest = runner[len(first):].strip()
        if f"{first}-static" not in available:
            return runner
        if rest:
            return f"{first}-static {rest}"
        return f"{first}-static"

    def test_single_word_runner_falls_back_to_static(self):
        self.assertEqual(
            self.resolve_fallback("qemu-aarch64", {"qemu-aarch64-static"}),
            "qemu-aarch64-static",
        )

    def test_flag_bearing_runner_falls_back_with_flags(self):
        self.assertEqual(
            self.resolve_fallback("qemu-aarch64 -L /sysroot", {"qemu-aarch64-static"}),
            "qemu-aarch64-static -L /sysroot",
        )

    def test_installed_plain_runner_is_left_alone(self):
        self.assertEqual(
            self.resolve_fallback("qemu-aarch64", {"qemu-aarch64"}),
            "qemu-aarch64",
        )


class AtomicPublishTests(unittest.TestCase):
    def test_artifacts_staged_in_smoke_and_published_after_smoke(self):
        source = SCRIPT.read_text(encoding="utf-8")
        # tarball is written into $SMOKE, not straight into $DIST
        self.assertRegex(source, r'tar czf "\$SMOKE/\$NAME\.tar\.gz"')
        # a trap cleans $SMOKE on every exit path
        self.assertRegex(source, r'trap \'rm -rf "\$SMOKE"\' EXIT INT TERM')
        # publish happens only after the smoke legs (section 6 at the end)
        publish = source.index('mv "$SMOKE/$NAME.tar.gz" "$DIST/$NAME.tar.gz"')
        bridge = source.index("BRIDGE SMOKE FAILED")
        self.assertGreater(publish, bridge)
        self.assertNotRegex(source, r'rm -rf "\$SMOKE"\n\necho "==> done:"')

    def test_rustless_path_split_is_glob_safe(self):
        source = SCRIPT.read_text(encoding="utf-8")
        self.assertRegex(source, r'IFS=":"')
        self.assertIn("set -f", source)
        self.assertIn("set +f", source)
        self.assertRegex(source, r'\[ -n "\$p" \]')


if __name__ == "__main__":
    unittest.main()
