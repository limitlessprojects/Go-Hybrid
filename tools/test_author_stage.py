#!/usr/bin/env python3
"""Regression tests for tools/author_stage.py security and fail-closed guards."""

from __future__ import annotations

import json
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import author_stage as mod


class AuthorStageSecurityTests(unittest.TestCase):
    def test_out_inside_repo_rejects_sibling_prefix_and_traversal(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp) / "Go-Hybrid"
            root.mkdir()
            sibling = pathlib.Path(tmp) / "Go-Hybrid-evil"
            sibling.mkdir()

            self.assertTrue(mod.out_inside_repo(root / "automation" / "land-queue" / "a", root))
            self.assertTrue(mod.out_inside_repo(root, root))
            self.assertFalse(mod.out_inside_repo(sibling / "out", root))
            self.assertFalse(mod.out_inside_repo(root / ".." / "Go-Hybrid-evil" / "out", root))

    def test_scope_ok_rejects_backslashes_renames_and_traversal(self):
        good = "+++ b/compiler/crates/hy-check/src/lib.rs\t2026-12-10 00:00:00Z\n@@ -1 +1 @@\n-a\n+b\n"
        self.assertTrue(mod.scope_ok(good))

        backslash = "+++ b/compiler\\..\\README.md\n@@ -1 +1 @@\n-a\n+b\n"
        self.assertFalse(mod.scope_ok(backslash))

        rename_outside = (
            "diff --git a/compiler/foo.rs b/README.md\n"
            "similarity index 100%\n"
            "rename from compiler/foo.rs\n"
            "rename to README.md\n"
        )
        self.assertFalse(mod.scope_ok(rename_outside))

        dot_seg = "+++ b/compiler/./crates/hy-check/src/lib.rs\n@@ -1 +1 @@\n-a\n+b\n"
        self.assertFalse(mod.scope_ok(dot_seg))

    def test_run_author_rejects_non_positive_max_rounds_and_outside_out(self):
        rc = mod.run_author(1, mod.QUEUE / "author-1", max_rounds=0, brain="specialized")
        self.assertEqual(rc, 2)

        outside = mod.ROOT.parent / (mod.ROOT.name + "-escape") / "author-1"
        rc2 = mod.run_author(1, outside, max_rounds=1, brain="specialized")
        self.assertEqual(rc2, 2)

    def test_run_author_handles_null_title_without_typeerror(self):
        with mock.patch.object(mod, "dirty", return_value=False), \
             mock.patch.object(mod, "api_get", return_value={"number": 999999, "title": None, "body": "no fence"}), \
             mock.patch.object(mod, "write_blocked", return_value=3) as wb:
            rc = mod.run_author(999999, mod.QUEUE / "author-999999", max_rounds=1, brain="specialized")
            self.assertEqual(rc, 3)
            self.assertTrue(wb.called)

    def test_chat_rejects_malformed_response(self):
        class FakeResp:
            def __init__(self, payload):
                self._raw = json.dumps(payload).encode("utf-8")
            def read(self):
                return self._raw
            def __enter__(self):
                return self
            def __exit__(self, *a):
                return False

        with mock.patch.dict("os.environ", {"AUTHOR_API_BASE": "https://example.invalid", "AUTHOR_MODEL": "m"}), \
             mock.patch("urllib.request.urlopen", return_value=FakeResp({"choices": []})):
            with self.assertRaises(RuntimeError):
                mod.chat([{"role": "user", "content": "hi"}])


if __name__ == "__main__":
    unittest.main()
