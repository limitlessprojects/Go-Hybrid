"""Offline unit tests for tools/autoland.py fail-closed validation and rollback."""
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location(
    "autoland", Path(__file__).with_name("autoland.py")
)
AUTOLAND = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(AUTOLAND)


def _cp(rc=0, stdout="", stderr=""):
    return subprocess.CompletedProcess([], rc, stdout, stderr)


class AutolandFailClosedTests(unittest.TestCase):
    def test_slug_path_traversal_is_rejected(self):
        with tempfile.TemporaryDirectory() as td:
            queue = Path(td) / "land-queue"
            queue.mkdir()
            with patch.object(AUTOLAND, "QUEUE", queue):
                for bad in ("../escape", "a/b", "..", ".", ""):
                    with self.subTest(slug=bad):
                        rc = AUTOLAND.run_bundle(bad, live=False, token_env="GITHUB_TOKEN")
                        self.assertEqual(rc, 2)

    def test_malformed_or_non_dict_meta_fails_closed(self):
        with tempfile.TemporaryDirectory() as td:
            queue = Path(td) / "land-queue"
            b1 = queue / "bad-json"
            b1.mkdir(parents=True)
            (b1 / "meta.json").write_text("{broken", encoding="utf-8")
            b2 = queue / "non-dict"
            b2.mkdir(parents=True)
            (b2 / "meta.json").write_text("[1, 2, 3]", encoding="utf-8")
            with patch.object(AUTOLAND, "QUEUE", queue):
                self.assertEqual(AUTOLAND.run_bundle("bad-json", live=False, token_env="GITHUB_TOKEN"), 2)
                self.assertEqual(AUTOLAND.run_bundle("non-dict", live=False, token_env="GITHUB_TOKEN"), 2)

    def test_missing_or_invalid_issue_or_expected_code_fails_closed(self):
        with tempfile.TemporaryDirectory() as td:
            queue = Path(td) / "land-queue"
            for slug, payload in (
                ("no-issue", {"expected_code": "HYB-E0001"}),
                ("bool-issue", {"issue": True, "expected_code": "HYB-E0001"}),
                ("zero-issue", {"issue": 0, "expected_code": "HYB-E0001"}),
                ("bad-expected", {"issue": 42, "expected_code": 123}),
            ):
                d = queue / slug
                d.mkdir(parents=True)
                (d / "meta.json").write_text(json.dumps(payload), encoding="utf-8")
                (d / "repro.hy").write_text("fn main() {}\n", encoding="utf-8")
                (d / "fix.patch").write_text("", encoding="utf-8")
                with patch.object(AUTOLAND, "QUEUE", queue):
                    self.assertEqual(AUTOLAND.run_bundle(slug, live=False, token_env="GITHUB_TOKEN"), 2)

    def test_land_commit_resets_head_when_push_fails(self):
        calls = []

        def fake_sh(args, cwd=None, **kw):
            calls.append(args)
            if args[:3] == ["git", "rev-parse", "HEAD"]:
                return _cp(0, "deadbeef0000\n", "")
            if args[:3] == ["git", "push", "origin"]:
                return _cp(1, "", "remote rejected")
            return _cp(0, "", "")

        with patch.object(AUTOLAND, "sh", side_effect=fake_sh):
            with self.assertRaises(RuntimeError) as cm:
                AUTOLAND.land_commit("s1", {"issue": 7, "expected_code": "HYB-E1"}, "repro.hy")
        self.assertIn("push failed", str(cm.exception))
        self.assertIn(["git", "reset", "--hard", "deadbeef0000"], calls)

    def test_land_commit_resets_head_when_land_assert_fails(self):
        calls = []

        def fake_sh(args, cwd=None, **kw):
            calls.append(args)
            if args[:3] == ["git", "rev-parse", "HEAD"]:
                return _cp(0, "aaaa1111\n", "")
            if args[:2] == ["git", "ls-remote"]:
                return _cp(0, "bbbb2222\trefs/heads/main\n", "")
            return _cp(0, "", "")

        with patch.object(AUTOLAND, "sh", side_effect=fake_sh), \
             patch.object(AUTOLAND.time, "sleep", return_value=None):
            with self.assertRaises(RuntimeError) as cm:
                AUTOLAND.land_commit("s2", {"issue": 8, "expected_code": "HYB-E2"}, "repro.hy")
        self.assertIn("LAND-ASSERT failed", str(cm.exception))
        self.assertIn(["git", "reset", "--hard", "aaaa1111"], calls)

    def test_record_step_scopes_git_add_and_fails_on_push_error(self):
        with tempfile.TemporaryDirectory() as td:
            queue = Path(td) / "land-queue"
            d = queue / "b1"
            d.mkdir(parents=True)
            (d / "meta.json").write_text(json.dumps({"issue": 99, "expected_code": "HYB-E99"}), encoding="utf-8")
            (d / "repro.hy").write_text("fn main() {}\n", encoding="utf-8")
            (d / "fix.patch").write_text("diff", encoding="utf-8")
            calls = []

            def fake_sh(args, cwd=None, **kw):
                calls.append(args)
                if args[:3] == ["git", "push", "origin"]:
                    return _cp(1, "", "record push failed")
                return _cp(0, "", "")

            with patch.object(AUTOLAND, "QUEUE", queue), \
                 patch.object(AUTOLAND, "build", return_value=None), \
                 patch.object(AUTOLAND, "check_repro", side_effect=[(0, ""), (1, "HYB-E99")]), \
                 patch.object(AUTOLAND, "battery", return_value=[("workspace", True, "")]), \
                 patch.object(AUTOLAND, "land_commit", return_value="1234567890abcdef"), \
                 patch.object(AUTOLAND, "sh", side_effect=fake_sh):
                with self.assertRaises(RuntimeError) as cm:
                    AUTOLAND.run_bundle("b1", live=True, token_env="GITHUB_TOKEN")
            self.assertIn("record git push failed", str(cm.exception))
            self.assertIn(["git", "add", "--", str(d / "meta.json")], calls)
            self.assertIn(["git", "reset", "--hard", "1234567890abcdef"], calls)

    def test_revert_unstages_before_checkout_and_clean(self):
        calls = []
        with patch.object(AUTOLAND, "sh", side_effect=lambda a, **kw: (calls.append(a), _cp())[1]):
            AUTOLAND.revert()
        self.assertEqual(
            calls,
            [
                ["git", "reset", "--quiet", "HEAD"],
                ["git", "checkout", "--", "."],
                ["git", "clean", "-fd"],
            ],
        )


if __name__ == "__main__":
    unittest.main()
