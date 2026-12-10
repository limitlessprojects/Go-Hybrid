#!/usr/bin/env python3
"""Offline regression tests for tools/triage_bot.py hardening."""

import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import triage_bot as tb


class _FakeResp:
    def __init__(self, body, headers=None, status=200):
        self._body = body
        self.headers = headers or {}
        self.status = status

    def read(self):
        return self._body

    def __enter__(self):
        return self

    def __exit__(self, *args):
        return False


class TriageBotHardeningTests(unittest.TestCase):
    def test_req_handles_non_numeric_ratelimit_header(self):
        gh = tb.Gh("owner/repo", "tok")
        resp = _FakeResp(b'{"ok": true}', headers={"x-ratelimit-remaining": "not-a-number", "x-ratelimit-resource": "core"})
        with patch.object(tb, "urlopen", return_value=resp):
            status, data = gh.req("GET", "/test")
        self.assertEqual(status, 200)
        self.assertEqual(data, {"ok": True})
        self.assertIsNone(gh.remaining)

    def test_req_raises_runtime_error_on_invalid_json_and_utf8(self):
        gh = tb.Gh("owner/repo", "tok")
        with patch.object(tb, "urlopen", return_value=_FakeResp(b"<html>bad gateway</html>")):
            with self.assertRaises(RuntimeError):
                gh.req("GET", "/bad-json")
        with patch.object(tb, "urlopen", return_value=_FakeResp(b"\xff\xfe")):
            with self.assertRaises(RuntimeError):
                gh.req("GET", "/bad-utf8")

    def test_paginate_avoids_duplicate_per_page_and_fails_closed_on_404(self):
        seen = []
        gh = tb.Gh("owner/repo", "tok")
        def fake_req(method, path, body=None):
            seen.append(path)
            return 200, [{"id": 1}]
        with patch.object(gh, "req", side_effect=fake_req):
            items = gh.paginate("/repos/owner/repo/pulls/1/files?per_page=100")
        self.assertEqual(len(items), 1)
        self.assertEqual(seen[0].count("per_page="), 1, seen[0])

        with patch.object(gh, "req", return_value=(404, None)):
            with self.assertRaises(RuntimeError):
                gh.paginate("/repos/owner/repo/missing")

    def test_load_cfg_rejects_unsorted_wildcard_holds_without_assert(self):
        with tempfile.TemporaryDirectory() as td:
            cfg_path = Path(td) / "cfg.json"
            cfg_path.write_text(json.dumps({"wildcard_holds": [10, 2]}), encoding="utf-8")
            with patch.object(tb, "CONFIG_PATH", cfg_path):
                with self.assertRaises(ValueError):
                    tb.load_cfg()

    def test_load_token_rejects_whitespace_only_token_file_and_env(self):
        with tempfile.TemporaryDirectory() as td:
            tf = Path(td) / "tok"
            tf.write_text("   \n\t  ", encoding="utf-8")
            args = SimpleNamespace(token_file=str(tf), token_env=None)
            with self.assertRaises(SystemExit):
                tb.load_token(args)
            args2 = SimpleNamespace(token_file=None, token_env="TEST_BLANK_TOK")
            with patch.dict(os.environ, {"TEST_BLANK_TOK": "   ", "GITHUB_TOKEN": "   "}, clear=False):
                with patch.object(tb, "DEFAULT_TOKEN_FILE", str(Path(td) / "missing")):
                    with self.assertRaises(SystemExit):
                        tb.load_token(args2)

    def test_collect_fails_closed_on_missing_main_commit(self):
        gh = tb.Gh("owner/repo", "tok")
        with patch.object(gh, "paginate", return_value=[]), patch.object(gh, "get", return_value=None):
            with self.assertRaises(RuntimeError):
                tb.collect({}, gh, SimpleNamespace(jobs=1))


if __name__ == "__main__":
    unittest.main()
