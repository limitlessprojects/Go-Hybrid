#!/usr/bin/env python3
"""Regression tests for install.sh tag validation, checksum handling, and rollback."""

from __future__ import annotations

import hashlib
import os
import stat
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
INSTALL_SH = REPO_ROOT / "install.sh"


def _make_executable(path: Path, body: str) -> None:
    path.write_text(body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def _arch_id() -> str:
    m = os.uname().machine
    if m == "x86_64":
        return "amd64"
    if m in ("aarch64", "arm64"):
        return "arm64"
    raise unittest.SkipTest(f"unsupported arch {m}")


def _os_id() -> str:
    s = os.uname().sysname
    if s == "Linux":
        return "linux"
    if s == "Darwin":
        return "darwin"
    raise unittest.SkipTest(f"unsupported os {s}")


def _build_release_tarball(dest_dir: Path, tag: str, hyb_script: str) -> tuple[Path, str]:
    asset = f"hybrid-{tag}-{_os_id()}-{_arch_id()}.tar.gz"
    tar_path = dest_dir / asset
    pkg_dir = dest_dir / f"hybrid-{tag}"
    (pkg_dir / "runtime").mkdir(parents=True, exist_ok=True)
    (pkg_dir / "runtime" / "marker.txt").write_text(tag, encoding="utf-8")
    _make_executable(pkg_dir / "hyb", hyb_script)
    with tarfile.open(tar_path, "w:gz") as tf:
        tf.add(pkg_dir, arcname=f"hybrid-{tag}")
    digest = hashlib.sha256(tar_path.read_bytes()).hexdigest()
    return tar_path, digest


class InstallShHardeningTests(unittest.TestCase):
    def test_api_fallback_rejects_path_traversal_tag(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            fake_bin = root / "fakebin"
            fake_bin.mkdir()
            _make_executable(
                fake_bin / "curl",
                """#!/bin/sh
for a in "$@"; do
  case "$a" in
    -o) shift_next=1 ;;
    *)
      if [ "${shift_next:-0}" = "1" ]; then
        out="$a"
        shift_next=0
      fi
      ;;
  esac
done
case "$*" in
  *releases/latest*-I*|*-fsSI*releases/latest*)
    exit 1
    ;;
  *api.github.com*releases/latest*)
    printf '{"tag_name": "../../evil"}\n' > "$out"
    exit 0
    ;;
esac
exit 1
""",
            )
            env = {
                "PATH": f"{fake_bin}:/usr/bin:/bin",
                "HOME": str(root / "home"),
                "HYB_INSTALL_DIR": str(root / "install"),
                "HYB_BIN_DIR": str(root / "bin"),
            }
            proc = subprocess.run(
                ["sh", str(INSTALL_SH)],
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("invalid release tag", proc.stderr.lower())

    def test_missing_sha256_tools_reports_missing_tool_not_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            assets = root / "assets"
            assets.mkdir()
            tag = "v1.2.3"
            tar_path, digest = _build_release_tarball(assets, tag, "#!/bin/sh\nexit 0\n")
            sha_path = assets / f"{tar_path.name}.sha256"
            sha_path.write_text(f"{digest}  {tar_path.name}\n", encoding="utf-8")

            # Build a minimal PATH containing standard utilities EXCEPT sha256sum/shasum
            fake_bin = root / "fakebin"
            fake_bin.mkdir()
            for cmd in ("uname", "mktemp", "rm", "mkdir", "chmod", "tar", "cp", "mv", "cat", "sed", "head", "printf"):
                for p in ("/usr/bin", "/bin"):
                    src = Path(p) / cmd
                    if src.exists():
                        (fake_bin / cmd).symlink_to(src)
                        break
            _make_executable(
                fake_bin / "curl",
                f"""#!/bin/sh
out=""
url=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
name="${{url##*/}}"
cp "{assets}/$name" "$out"
""",
            )
            env = {
                "PATH": str(fake_bin),
                "HOME": str(root / "home"),
                "HYB_VERSION": tag,
                "HYB_INSTALL_DIR": str(root / "install"),
                "HYB_BIN_DIR": str(root / "bin"),
            }
            proc = subprocess.run(
                ["/bin/sh", str(INSTALL_SH)],
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("sha256sum", proc.stderr.lower())
            self.assertNotIn("mismatch", proc.stderr.lower())

    def test_multiline_checksum_manifest_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            assets = root / "assets"
            assets.mkdir()
            tag = "v1.2.3"
            tar_path, digest = _build_release_tarball(assets, tag, "#!/bin/sh\nexit 0\n")
            sha_path = assets / f"{tar_path.name}.sha256"
            sha_path.write_text(
                f"{digest}  {tar_path.name}\n"
                f"0000000000000000000000000000000000000000000000000000000000000000  other.tar.gz\n",
                encoding="utf-8",
            )
            fake_bin = root / "fakebin"
            fake_bin.mkdir()
            _make_executable(
                fake_bin / "curl",
                f"""#!/bin/sh
out=""
url=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
name="${{url##*/}}"
cp "{assets}/$name" "$out"
""",
            )
            env = {
                "PATH": f"{fake_bin}:/usr/bin:/bin",
                "HOME": str(root / "home"),
                "HYB_VERSION": tag,
                "HYB_INSTALL_DIR": str(root / "install"),
                "HYB_BIN_DIR": str(root / "bin"),
            }
            proc = subprocess.run(
                ["sh", str(INSTALL_SH)],
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("invalid checksum record", proc.stderr.lower())

    def test_post_install_verify_failure_rolls_back_previous_installation(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            install_dir = root / "install"
            bin_dir = root / "bin"
            (install_dir / "runtime").mkdir(parents=True)
            (install_dir / "bin").mkdir(parents=True)
            bin_dir.mkdir(parents=True)
            (install_dir / "runtime" / "marker.txt").write_text("old-v1", encoding="utf-8")
            _make_executable(install_dir / "bin" / "hyb", "#!/bin/sh\necho old-v1\n")
            _make_executable(bin_dir / "hyb", "#!/bin/sh\necho old-launcher\n")

            assets = root / "assets"
            assets.mkdir()
            tag = "v2.0.0"
            # Succeeds during pre-promote check (when HYB_RUNTIME_DIR points inside /tmp),
            # fails during post-install launcher verification (when HYB_RUNTIME_DIR points to install_dir).
            hyb_script = (
                "#!/bin/sh\n"
                f"case \"${{HYB_RUNTIME_DIR:-}}\" in '{install_dir}'*) exit 1 ;; esac\n"
                "exit 0\n"
            )
            tar_path, digest = _build_release_tarball(assets, tag, hyb_script)
            (assets / f"{tar_path.name}.sha256").write_text(
                f"{digest}  {tar_path.name}\n", encoding="utf-8"
            )

            fake_bin = root / "fakebin"
            fake_bin.mkdir()
            _make_executable(
                fake_bin / "curl",
                f"""#!/bin/sh
out=""
url=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
name="${{url##*/}}"
cp "{assets}/$name" "$out"
""",
            )
            env = {
                "PATH": f"{fake_bin}:/usr/bin:/bin",
                "HOME": str(root / "home"),
                "HYB_VERSION": tag,
                "HYB_INSTALL_DIR": str(install_dir),
                "HYB_BIN_DIR": str(bin_dir),
            }
            proc = subprocess.run(
                ["sh", str(INSTALL_SH)],
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertEqual(
                (install_dir / "runtime" / "marker.txt").read_text(encoding="utf-8"),
                "old-v1",
            )
            self.assertIn("old-launcher", (bin_dir / "hyb").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
