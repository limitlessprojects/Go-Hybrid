#!/usr/bin/env python3
"""Offline security and fail-closed unit tests for tools/triage_bot.py."""
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import triage_bot as tb  # noqa: E402


class _FakeResp:
    def __init__(self, status=200, body=b"[]", headers=None):
        self.status = status
        self._body = body
        self.headers = headers or {}

    def read(self):
        return self._body

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


class TriageBotSecurityTests(unittest.TestCase):
    def test_req_blocks_non_github_and_http_urls_before_sending_token(self):
        gh = tb.Gh("owner/repo", "secret-token")
        for bad in ("http://api.github.com/repos/a/b", "https://evil.example/steal"):
            with patch.object(tb, "urlopen") as mock_open:
                with self.assertRaises(ValueError):
                    gh.req("GET", bad)
                mock_open.assert_not_called()

    def test_req_fails_closed_on_malformed_ratelimit_header(self):
        gh = tb.Gh("owner/repo", "secret-token")
        resp = _FakeResp(headers={"x-ratelimit-remaining": "not-an-int", "x-ratelimit-resource": "core"})
        with patch.object(tb, "urlopen", return_value=resp):
            with self.assertRaises(RuntimeError):
                gh.req("GET", "/repos/owner/repo/pulls")

    def test_paginate_fails_closed_on_404_or_non_list(self):
        gh = tb.Gh("owner/repo", "secret-token")
        with patch.object(gh, "req", return_value=(404, None)):
            with self.assertRaises(RuntimeError):
                gh.paginate("/repos/owner/repo/pulls")
        with patch.object(gh, "req", return_value=(200, {"items": "bad"})):
            with self.assertRaises(RuntimeError):
                gh.paginate("/repos/owner/repo/pulls")

    def test_load_cfg_rejects_unsorted_wildcard_holds_without_assert(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "triage_config.json"
            p.write_text(json.dumps({"wildcard_holds": [9, 2]}), encoding="utf-8")
            with patch.object(tb, "CONFIG_PATH", p):
                with self.assertRaises(ValueError):
                    tb.load_cfg()


if __name__ == "__main__":
    unittest.main()
