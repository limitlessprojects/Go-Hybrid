"""Offline regression tests: posting a board must not overwrite a marker quote."""
import contextlib
import copy
import importlib.util
import io
from pathlib import Path
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location(
    "triage_board_subject", Path(__file__).with_name("triage_bot.py")
)
TRIAGE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TRIAGE)
TITLE = "Triage Board (auto-updated daily — pin me)"
MARKER = "<!-- triage-bot:board:v1 -->"


def issue(number=42, **overrides):
    result = {"number": number, "title": TITLE, "body": "# Triage Board\n\n" + MARKER,
              "state": "open", "user": {"login": "maintainer"},
              "author_association": "OWNER"}
    result.update(overrides)
    return result


class FakeGitHub:
    repo = "fixture/repo"
    calls = 0
    remaining = 1000

    def __init__(self, hits=(), details=None, **search_overrides):
        self.search = {"items": list(hits), "total_count": len(hits),
                       "incomplete_results": False, **search_overrides}
        self.details = details or {item["number"]: item for item in hits}
        self.reads, self.writes = [], []

    def req(self, method, path, body=None):
        if method != "GET":
            raise AssertionError("unexpected request: " + method)
        self.reads.append(path)
        if path.startswith("/search/issues?"):
            return 200, copy.deepcopy(self.search)
        prefix = "/repos/fixture/repo/issues/"
        if path.startswith(prefix):
            value = self.details.get(int(path[len(prefix):]))
            return (200, copy.deepcopy(value)) if value else (404, None)
        raise AssertionError("unexpected path: " + path)

    def patch(self, path, body):
        self.writes.append(("PATCH", path, body))
        return {}

    def post(self, path, body):
        self.writes.append(("POST", path, body))
        return {"number": 43, "html_url": "https://example.invalid/issues/43"}


class BoardTarget(unittest.TestCase):
    def run_board(self, gh, *, board_issue=None, post=True):
        cfg = TRIAGE.load_cfg()
        cfg["repo"] = gh.repo
        cfg.pop("board_issue", None)
        if board_issue is not None:
            cfg["board_issue"] = board_issue
        args = SimpleNamespace(pareto=None, from_scan=None, post=post, jobs=1)
        with patch.object(TRIAGE, "load_cfg", return_value=cfg), \
                patch.object(TRIAGE, "load_token", return_value="offline-unused"), \
                patch.object(TRIAGE, "Gh", return_value=gh), \
                patch.object(TRIAGE, "collect", return_value=([], "a" * 40)), \
                contextlib.redirect_stdout(io.StringIO()):
            TRIAGE.cmd_board(args)

    def assert_no_write(self, gh, **kwargs):
        with self.assertRaises(RuntimeError):
            self.run_board(gh, **kwargs)
        self.assertEqual(gh.writes, [])

    def test_configured_target_is_used_without_search(self):
        gh = FakeGitHub([issue(99)], details={42: issue()})
        self.run_board(gh, board_issue=42)
        self.assertEqual(gh.reads, ["/repos/fixture/repo/issues/42"])
        self.assertEqual(gh.writes[0][:2], ("PATCH", "/repos/fixture/repo/issues/42"))

    def test_wrong_search_hit_first_does_not_receive_the_board(self):
        unrelated = issue(99, title="A bug report quoting the board marker",
                          user={"login": "contributor"}, author_association="NONE")
        gh = FakeGitHub([unrelated, issue()])
        self.run_board(gh)
        self.assertEqual(gh.writes[0][:2], ("PATCH", "/repos/fixture/repo/issues/42"))

    def test_copied_title_and_marker_do_not_establish_board_ownership(self):
        copied = issue(99, user={"login": "contributor"}, author_association="NONE")
        gh = FakeGitHub([copied, issue()])
        self.run_board(gh)
        self.assertEqual(gh.writes[0][:2], ("PATCH", "/repos/fixture/repo/issues/42"))

    def test_multiple_trusted_candidates_fail_closed(self):
        self.assert_no_write(FakeGitHub([issue(42), issue(43)]))

    def test_missing_configured_target_does_not_create_or_fall_back(self):
        self.assert_no_write(FakeGitHub([issue(99)]), board_issue=42)

    def test_invalid_configured_target_fails_closed(self):
        for changed in ({"state": "closed"}, {"body": "Ordinary issue"},
                        {"pull_request": {"url": "https://example.invalid/pr/42"}}):
            with self.subTest(changed=changed):
                gh = FakeGitHub([issue(99)], details={42: issue(**changed)})
                self.assert_no_write(gh, board_issue=42)

    def test_invalid_configured_number_fails_before_requests(self):
        for number in (0, -1, True, "42"):
            with self.subTest(number=number):
                gh = FakeGitHub()
                self.assert_no_write(gh, board_issue=number)
                self.assertEqual(gh.reads, [])

    def test_discovered_target_is_rechecked_before_writing(self):
        gh = FakeGitHub([issue()], details={42: issue(state="closed")})
        self.assert_no_write(gh)

    def test_incomplete_or_truncated_search_fails_closed(self):
        for change in ({"incomplete_results": True}, {"total_count": 2}):
            with self.subTest(change=change):
                self.assert_no_write(FakeGitHub([issue()], **change))

    def test_unconfigured_empty_search_creates_a_board(self):
        gh = FakeGitHub()
        self.run_board(gh)
        self.assertEqual(gh.writes[0][:2], ("POST", "/repos/fixture/repo/issues"))
        self.assertEqual(gh.writes[0][2]["title"], TITLE)
        self.assertIn(MARKER, gh.writes[0][2]["body"])

    def test_actions_authored_board_can_be_discovered(self):
        board = issue(user={"login": "github-actions[bot]"}, author_association="NONE")
        gh = FakeGitHub([board])
        self.run_board(gh)
        self.assertEqual(gh.writes[0][:2], ("PATCH", "/repos/fixture/repo/issues/42"))

    def test_print_only_never_selects_or_writes_an_issue(self):
        gh = FakeGitHub([issue(99)])
        self.run_board(gh, board_issue=42, post=False)
        self.assertEqual(gh.reads, [])
        self.assertEqual(gh.writes, [])


class MergeGate(unittest.TestCase):
    @staticmethod
    def _cand(number):
        return {
            "number": number,
            "title": "PR %d" % number,
            "author": "alice",
            "age_days": 1.0,
            "additions": 10,
            "files": 1,
            "tests_included": True,
            "behind_by": 0,
            "score": 8,
            "bucket": "LAND-CANDIDATE",
            "action": "Verify",
            "wildcard_hold": False,
        }

    def test_worktree_add_bytes_stderr_records_setup_fail_and_continues(self):
        items = [self._cand(101), self._cand(102)]

        def fake_run(cmd, **kwargs):
            if "worktree" in cmd and "add" in cmd and any("101" in arg for arg in cmd):
                raise subprocess.CalledProcessError(
                    128, cmd, stderr=b"fatal: worktree exists\nhint: check path\n"
                )
            return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

        with patch.object(TRIAGE.subprocess, "run", side_effect=fake_run):
            verdicts = TRIAGE.merge_gate(items, "a" * 40, top_k=2)

        self.assertEqual(
            verdicts[101], "SETUP-FAIL: fatal: worktree exists hint: check path"
        )
        self.assertEqual(verdicts[102], "MERGE-CLEAN")
        self.assertEqual(items[0]["merge_gate"], verdicts[101])
        self.assertEqual(items[1]["merge_gate"], "MERGE-CLEAN")

    def test_fetch_uses_text_capture_and_records_stderr(self):
        items = [self._cand(201)]
        seen_fetch_kwargs = []

        def fake_run(cmd, **kwargs):
            if "fetch" in cmd:
                seen_fetch_kwargs.append(kwargs)
                raise subprocess.CalledProcessError(128, cmd, stderr="fatal: remote error")
            return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

        with patch.object(TRIAGE.subprocess, "run", side_effect=fake_run):
            verdicts = TRIAGE.merge_gate(items, "b" * 40, top_k=1)

        self.assertTrue(seen_fetch_kwargs[0].get("capture_output"))
        self.assertTrue(seen_fetch_kwargs[0].get("text"))
        self.assertEqual(verdicts[201], "SETUP-FAIL: fatal: remote error")

    def test_merge_nonzero_empty_output_records_exit_status(self):
        items = [self._cand(301)]

        def fake_run(cmd, **kwargs):
            if "merge" in cmd:
                return subprocess.CompletedProcess(cmd, 2, stdout="", stderr="")
            return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

        with patch.object(TRIAGE.subprocess, "run", side_effect=fake_run):
            verdicts = TRIAGE.merge_gate(items, "c" * 40, top_k=1)

        self.assertEqual(verdicts[301], "MERGE-ERROR: exit status 2")

    def test_timeout_records_setup_timeout_and_continues(self):
        items = [self._cand(401), self._cand(402)]

        def fake_run(cmd, **kwargs):
            if "fetch" in cmd and "+refs/pull/401/head" in cmd:
                raise subprocess.TimeoutExpired(cmd, 120)
            return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

        with patch.object(TRIAGE.subprocess, "run", side_effect=fake_run):
            verdicts = TRIAGE.merge_gate(items, "d" * 40, top_k=2)

        self.assertEqual(verdicts[401], "SETUP-TIMEOUT: 120s")
        self.assertEqual(verdicts[402], "MERGE-CLEAN")

    def test_render_board_sanitizes_verdict_newlines_and_pipes(self):
        cfg = TRIAGE.load_cfg()
        md, _ = TRIAGE.render_board(
            cfg, [], [], {501: "SETUP-FAIL: line1\nline2 | pipe"}, "2026-12-06 13:50 UTC"
        )
        self.assertIn("| #501 | SETUP-FAIL: line1 line2 \\| pipe |", md)


if __name__ == "__main__":
    unittest.main()
