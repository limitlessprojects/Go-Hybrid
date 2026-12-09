#!/usr/bin/env python3
"""Hardening tests for install.sh: CLI args, root dir guard, wget fallback, tag validation."""

import hashlib
import io
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
REPO = "limitlessprojects/Go-Hybrid"
SHELL = shutil.which("sh")


def _build_fixture(root: Path, tag: str):
    install = root / "installed"
    bin_dir = root / "bin"
    shims = root / "shims"
    shims.mkdir()
    asset = f"hybrid-{tag}-linux-amd64.tar.gz"
    archive_path = root / asset
    with tarfile.open(archive_path, "w:gz") as archive:
        for name, contents, mode in (
            ("hyb", b"#!/bin/sh\nexit 0\n", 0o755),
            ("runtime/fixture.txt", b"ok\n", 0o644),
        ):
            info = tarfile.TarInfo(f"hybrid-{tag}/" + name)
            info.size, info.mode = len(contents), mode
            archive.addfile(info, io.BytesIO(contents))
    digest = hashlib.sha256(archive_path.read_bytes()).hexdigest()
    checksum = root / (asset + ".sha256")
    checksum.write_text(f"{digest}  {asset}\n", encoding="utf-8")
    (shims / "uname").write_text(
        '#!/bin/sh\ncase "$1" in -s) echo Linux;; -m) echo x86_64;; *) exit 2;; esac\n',
        encoding="utf-8",
    )
    (shims / "uname").chmod(0o755)
    return install, bin_dir, shims, asset, archive_path, checksum


@unittest.skipUnless(SHELL, "requires POSIX sh")
class InstallerHardeningTests(unittest.TestCase):
    def test_unexpected_cli_argument_exits_2(self):
        res = subprocess.run(
            [SHELL, str(ROOT / "install.sh"), "--unknown-flag"],
            capture_output=True,
            text=True,
        )
        self.assertEqual(res.returncode, 2)
        self.assertIn("unexpected argument", res.stderr)

    def test_root_install_dir_rejected(self):
        env = {k: v for k, v in os.environ.items() if not k.startswith("HYB_")}
        env["HYB_INSTALL_DIR"] = "/"
        res = subprocess.run(
            [SHELL, str(ROOT / "install.sh")],
            env=env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(res.returncode, 2)
        self.assertIn("root directory", res.stderr)

    def test_wget_only_environment_falls_back_cleanly(self):
        with tempfile.TemporaryDirectory(prefix="install-wget-") as td:
            root = Path(td)
            tag = "v0.9.1"
            install, bin_dir, shims, asset, archive_path, checksum = _build_fixture(root, tag)
            # Symlink essential POSIX tools into shims, omitting curl
            for tool in ("sed", "head", "mktemp", "rm", "mkdir", "cp", "mv", "chmod", "tar", "gzip", "sha256sum", "cat", "printf"):
                found = shutil.which(tool)
                if found:
                    (shims / tool).symlink_to(found)
            (shims / "wget").write_text(
                '#!/bin/sh\n'
                '[ "$1" = "-qO" ] || exit 2\n'
                'out="$2"; url="$3"\n'
                'case "$url" in\n'
                f'  "https://api.github.com/repos/{REPO}/releases/latest")\n'
                f'    printf \'{{"tag_name": "{tag}"}}\\n\' > "$out";;\n'
                f'  "https://github.com/{REPO}/releases/download/{tag}/{asset}")\n'
                '    cp "$HYB_TEST_ARCHIVE" "$out";;\n'
                f'  "https://github.com/{REPO}/releases/download/{tag}/{asset}.sha256")\n'
                '    cp "$HYB_TEST_CHECKSUM" "$out";;\n'
                '  *) exit 2;;\n'
                'esac\n',
                encoding="utf-8",
            )
            (shims / "wget").chmod(0o755)
            env = {
                "PATH": str(shims),
                "HOME": str(root),
                "HYB_INSTALL_DIR": str(install),
                "HYB_BIN_DIR": str(bin_dir),
                "HYB_TEST_ARCHIVE": str(archive_path),
                "HYB_TEST_CHECKSUM": str(checksum),
            }
            res = subprocess.run([SHELL, str(ROOT / "install.sh")], env=env, capture_output=True, text=True)
            self.assertEqual(res.returncode, 0, f"stdout={res.stdout}\nstderr={res.stderr}")
            self.assertTrue((bin_dir / "hyb").is_file())

    def test_api_fallback_rejects_path_traversal_tag(self):
        with tempfile.TemporaryDirectory(prefix="install-badtag-") as td:
            root = Path(td)
            install, bin_dir, shims, _, _, _ = _build_fixture(root, "v0.9.1")
            (shims / "curl").write_text(
                '#!/bin/sh\n'
                'if [ "$1" = "-fsSI" ]; then exit 22; fi\n'
                'printf \'{"tag_name": "../evil"}\\n\' > "$4"\n',
                encoding="utf-8",
            )
            (shims / "curl").chmod(0o755)
            env = {k: v for k, v in os.environ.items() if not k.startswith("HYB_")}
            env["PATH"] = f"{shims}:{env.get('PATH', '')}"
            env["HYB_INSTALL_DIR"] = str(install)
            env["HYB_BIN_DIR"] = str(bin_dir)
            res = subprocess.run([SHELL, str(ROOT / "install.sh")], env=env, capture_output=True, text=True)
            self.assertEqual(res.returncode, 2, f"stdout={res.stdout}\nstderr={res.stderr}")
            self.assertIn("invalid resolved release tag", res.stderr)


if __name__ == "__main__":
    unittest.main()
