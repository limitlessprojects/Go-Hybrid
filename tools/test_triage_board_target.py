"""Offline regression tests: posting a board must not overwrite a marker quote."""
import contextlib
import copy
import importlib.util
import io
from pathlib import Path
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




class TriageBotHardeningTests(unittest.TestCase):
    def test_validate_api_url_blocks_non_github_and_http(self):
        self.assertEqual(
            TRIAGE._validate_api_url("/repos/o/r/pulls"),
            "https://api.github.com/repos/o/r/pulls",
        )
        self.assertEqual(
            TRIAGE._validate_api_url("https://api.github.com/repos/o/r/pulls"),
            "https://api.github.com/repos/o/r/pulls",
        )
        for bad in (
            "",
            "http://api.github.com/repos/o/r/pulls",
            "https://evil.example/repos/o/r",
            "file:///etc/passwd",
            "repos/o/r",
        ):
            with self.subTest(bad=bad):
                with self.assertRaises(ValueError):
                    TRIAGE._validate_api_url(bad)

    def test_load_cfg_rejects_unsorted_wildcard_holds_without_assert(self):
        import tempfile
        with tempfile.TemporaryDirectory() as td:
            bad_cfg = Path(td) / "triage_config.json"
            bad_cfg.write_text('{"wildcard_holds": [10, 2]}', encoding="utf-8")
            with patch.object(TRIAGE, "CONFIG_PATH", bad_cfg):
                with self.assertRaises(RuntimeError):
                    TRIAGE.load_cfg()

    def test_collect_handles_null_title_labels_and_head(self):
        class MiniGh:
            repo = "fixture/repo"
            def paginate(self, path, **kw):
                if "/pulls?" in path:
                    return [{
                        "number": 7,
                        "title": None,
                        "user": None,
                        "created_at": "2026-01-01T00:00:00Z",
                        "updated_at": "2026-01-01T00:00:00Z",
                        "labels": [None, {"name": "bug"}, {}],
                        "head": None,
                    }]
                return []
            def get(self, path):
                if path.endswith("/commits/main"):
                    return {"sha": "a" * 40}
                return {}

        with contextlib.redirect_stdout(io.StringIO()):
            items, _ = TRIAGE.collect({}, MiniGh(), SimpleNamespace(jobs=1))
        self.assertEqual(len(items), 1)
        self.assertEqual(items[0]["title"], "")
        self.assertEqual(items[0]["author"], "unknown")
        self.assertEqual(items[0]["current_labels"], ["bug"])
        self.assertEqual(items[0]["head_sha"], "")

    def test_render_board_sanitizes_multiline_titles(self):
        cfg = TRIAGE.load_cfg()
        item = {
            "number": 12,
            "title": "fix: line1\n| injected |\rline2",
            "author": "alice",
            "age_days": 1.0,
            "additions": 10,
            "files": 1,
            "tests_included": True,
            "behind_by": 0,
            "score": 8,
            "action": "Verify",
            "bucket": "LAND-CANDIDATE",
            "wildcard_hold": False,
        }
        md, _ = TRIAGE.render_board(cfg, [item], [], {}, "2026-01-01 00:00 UTC")
        row = [ln for ln in md.splitlines() if ln.startswith("| #12 |")][0]
        self.assertNotIn("\n", row)
        self.assertNotIn("\r", row)
        self.assertIn("fix: line1 \\| injected \\| line2", row)

    def test_merge_gate_rejects_flag_like_main_sha_and_negative_top_k(self):
        for bad_sha in ("--strategy=ours", "not-a-sha", "12345", ""):
            with self.subTest(bad_sha=bad_sha):
                with self.assertRaises(ValueError):
                    TRIAGE.merge_gate([], bad_sha, 1)
        with self.assertRaises(ValueError):
            TRIAGE.merge_gate([], "a" * 40, -1)

    def test_cmd_approve_rejects_negative_max_and_handles_null_head(self):
        class MiniGh:
            repo = "fixture/repo"
            calls = 0
            remaining = 500
            def paginate(self, path, **kw):
                if "/pulls?" in path:
                    return [{"number": 1, "head": None}, {"number": 2, "head": {"sha": "b" * 40}}]
                return [{"id": 99, "head_sha": "b" * 40, "name": "CI"}]
            def req(self, method, path, body=None):
                raise AssertionError("should not approve in dry mode")

        cfg = TRIAGE.load_cfg()
        with patch.object(TRIAGE, "load_cfg", return_value=cfg), \
                patch.object(TRIAGE, "load_token", return_value="tok"), \
                patch.object(TRIAGE, "Gh", return_value=MiniGh()):
            with self.assertRaises(ValueError):
                TRIAGE.cmd_approve(SimpleNamespace(max=-1, dry=True))
            with contextlib.redirect_stdout(io.StringIO()):
                TRIAGE.cmd_approve(SimpleNamespace(max=5, dry=True))


if __name__ == "__main__":
    unittest.main()
